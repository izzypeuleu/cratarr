/*
 * Which of Cratarr's two addresses the app uses (as Finamp's "Prefer local network"): the local network address while
 * it is preferred and answers (nearer, and the only one a VPN that carries just the local network reaches), else the
 * public one; when neither answers, the one in use stays. Answering is tried, as Finamp does, rather than told from the
 * Wi-Fi's name as Home Assistant's app does: that needs location access, and misses a VPN. Looked at
 * when the app starts, when the network changes (Wi-Fi, mobile data, a VPN going up or down), and when the address in
 * use stops answering. Whatever was set up on the other address (a queued track, a download) is read from the one in
 * use ([rewrite]).
 *
 * The local address is plain http on a network the app cannot vouch for: on another Wi-Fi the same address may be
 * anyone's. It is used, and its page may talk to the app ([trusts]), only when it answers as the same Cratarr as the
 * public address (the health check's `instance`; the audit, 2026-10-29) and signs a fresh challenge with the key learned
 * at the public address ([provesHome]; 0.19.3: the id is anyone's to repeat), looked at again on each network change.
 * Until then nothing of the session goes there, its health check included.
 */
package app.cratarr

import android.content.Context
import android.net.ConnectivityManager
import android.net.Network
import android.net.Uri
import android.os.SystemClock
import android.util.Log
import org.json.JSONObject
import java.net.HttpURLConnection
import java.net.URL
import java.util.concurrent.Executors
import java.util.concurrent.ScheduledExecutorService
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicBoolean

object Reach {
    private const val TAG = "CratarrReach"
    /** The local address answers this fast or not at all (away, its address leads nowhere). */
    private const val LOCAL_MS = 1_500
    private const val PUBLIC_MS = 5_000
    /** After a network change, this long for it to settle (a VPN comes up after the network it runs over). */
    private const val SETTLE_MS = 1_500L
    /** Failures look again at most this often. */
    private const val AGAIN_MS = 10_000L

    private val asks = Executors.newCachedThreadPool()
    private val later: ScheduledExecutorService = Executors.newSingleThreadScheduledExecutor()
    private val checking = AtomicBoolean(false)
    @Volatile private var checked = 0L
    private var watching = false
    /** The local address's origin while it answered as the app's own Cratarr on this network; null otherwise. */
    @Volatile private var localTrusted: String? = null

    /** A health check's answer: the address that gave it, its status (null: none), and whether Cratarr gave it (its
     *  `{"status": "ok", "instance": "<this install's id>"}`), or its proxy asking for a sign-in on Cratarr's sign-in page (decision 0039:
     *  401 with Cratarr's `Cookie` challenge; the page then shows the sign-in page). */
    data class Health(val at: String, val code: Int?, val cratarr: Boolean, val instance: String? = null)

    /** Cratarr's health check for [url] within [ms]: answered at [url], or at the address it is sent on to for good
     *  (301, 308: `http://` typed where only `https://` is served, say). Blocking. */
    fun reach(context: Context, url: String, ms: Int = PUBLIC_MS, anyway: Boolean = false, moves: Int = 2, session: Boolean = true): Health {
        val base = url.trimEnd('/')
        val c = try {
            Net.open(context, "$base/api/health", anyway, session)
        } catch (e: Exception) {
            return Health(url, null, false)
        }
        return try {
            // Android's own connection does not follow http to https; the WebView would, off Cratarr's addresses.
            c.instanceFollowRedirects = false
            // Not a page load: refused, it is a 401 rather than the way to the sign-in page.
            c.setRequestProperty("Accept", "application/json")
            c.connectTimeout = ms
            c.readTimeout = ms
            val code = Net.code(context, c)
            val to = c.getHeaderField("Location")?.takeIf { code == 301 || code == 308 }
                ?.let { URL(c.url, it).toString() }?.takeIf { it.endsWith("/api/health") }?.removeSuffix("/api/health")
            when {
                to != null && to != base && moves > 0 -> reach(context, to, ms, anyway, moves - 1, session)
                code == 200 -> head(c).let { body ->
                    Health(url, code, isCratarr(body), instanceOf(body)).also { h -> if (h.cratarr) toldPage(context, h, body) }
                }
                else -> Health(url, code, code == 401 && Sessions.asksSignIn(c.getHeaderField("WWW-Authenticate")))
            }
        } catch (e: Exception) {
            Health(url, null, false)
        } finally {
            c.disconnect()
        }
    }

    /** The start of an answer's body: enough for Cratarr's health check, never all of some other server's page. */
    private fun head(c: HttpURLConnection): String = c.inputStream.use { s ->
        val buf = ByteArray(4_096)
        var n = 0
        while (n < buf.size) {
            val r = s.read(buf, n, buf.size - n)
            if (r < 0) break
            n += r
        }
        String(buf, 0, n)
    }

    /** Whether a health check's body is Cratarr's: see [Health]. */
    internal fun isCratarr(body: String) = try {
        // Known by its status and this install's id (since 2026-11-26 its health says no count of playlists).
        JSONObject(body).let { it.optString("status") == "ok" && !it.isNull("instance") && it.optString("instance").isNotEmpty() }
    } catch (e: Exception) {
        false
    }

    /** Cratarr's page as the app's own Cratarr told it (`web`, decision 0085), for [BundledPage]. */
    private fun toldPage(context: Context, h: Health, body: String) {
        val known = Prefs(context).instance
        if (known != null && h.instance != known) return
        BundledPage.told(context, try { BundledPage.of(JSONObject(body).optJSONObject("web")) } catch (e: Exception) { null })
    }

    private fun instanceOf(body: String) = try {
        JSONObject(body).optString("instance").takeIf { it.isNotEmpty() }
    } catch (e: Exception) {
        null
    }

    /** Whether the local address's health check [h] is the app's own Cratarr: its `instance` the one learned at the public
     *  address (none learned yet: any). Never learned here: the home address is not believed until it proves itself. */
    private fun ownCratarr(prefs: Prefs, h: Health): Boolean {
        if (!h.cratarr || h.code != 200) return false
        val known = prefs.instance
        return known == null || h.instance == known
    }

    /** The key the home address proves itself with, learned at the public address from a sign-in (0.19.3). */
    private val homeKeys = Sealed("cratarr-home-key", "home_key")

    /** HMAC-SHA256 of [challenge] under [key]'s text, in hex: the home address's proof, as Cratarr makes it
     *  (`access::home_proof`). */
    internal fun homeProof(key: String, challenge: String): String {
        val mac = javax.crypto.Mac.getInstance("HmacSHA256")
        mac.init(javax.crypto.spec.SecretKeySpec(key.toByteArray(Charsets.UTF_8), "HmacSHA256"))
        return mac.doFinal(challenge.toByteArray(Charsets.UTF_8)).joinToString("") { "%02x".format(it) }
    }

    /** Whether [proof] is [key]'s of [challenge], compared in constant time. */
    internal fun proves(key: String, challenge: String, proof: String): Boolean =
        java.security.MessageDigest.isEqual(homeProof(key, challenge).toByteArray(), proof.lowercase().toByteArray())

    /** The home key, asked with the session at the public address whose health [h] is Cratarr's answer (`/api/home/key`), and
     *  kept sealed. Blocking. */
    private fun learnHomeKey(context: Context, h: Health) {
        if (!h.cratarr || h.code != 200) return
        try {
            val c = Net.open(context, "${h.at.trimEnd('/')}/api/home/key")
            c.instanceFollowRedirects = false
            c.setRequestProperty("Accept", "application/json")
            c.connectTimeout = PUBLIC_MS
            c.readTimeout = PUBLIC_MS
            val key = if (Net.code(context, c) == 200) JSONObject(head(c)).optString("key") else ""
            c.disconnect()
            if (key.length == 64 && key.all { it in '0'..'9' || it in 'a'..'f' }) homeKeys.write(context, key)
        } catch (e: Exception) {
            Log.i(TAG, "home key not learned: ${e.message}")
        }
    }

    /** This app's own Cratarr at the home address [local], as its health [h] says, and proven so by its signature. Blocking. */
    private fun provenOwn(context: Context, prefs: Prefs, h: Health, local: String): Boolean =
        ownCratarr(prefs, h) && provesHome(context, local)

    /** Whether the home address [local] signs a fresh challenge with the home key: asked without the session. No key learned
     *  yet (never signed in at the public address): not proven. Blocking. */
    private fun provesHome(context: Context, local: String): Boolean {
        val key = homeKeys.read(context) ?: return false
        val challenge = ByteArray(16).also(java.security.SecureRandom()::nextBytes).joinToString("") { "%02x".format(it) }
        return try {
            val c = Net.open(context, "${local.trimEnd('/')}/api/health/proof?challenge=$challenge", anyway = true, session = false)
            c.instanceFollowRedirects = false
            c.setRequestProperty("Accept", "application/json")
            c.connectTimeout = LOCAL_MS
            c.readTimeout = LOCAL_MS
            val proven = c.responseCode == 200 && proves(key, challenge, JSONObject(head(c)).optString("proof"))
            c.disconnect()
            proven
        } catch (e: Exception) {
            false
        }
    }

    /** Whether the page at [origin] may talk to the app: any of its addresses but a local one over plain http, which
     *  only while it answered as the app's own Cratarr on this network (with no public address to compare it with, as
     *  before). */
    fun trusts(context: Context, origin: String): Boolean {
        val prefs = Prefs(context)
        val local = prefs.localAddress?.let(Prefs::originOf)
        val public = prefs.publicAddress?.let(Prefs::originOf)
        if (origin != local || origin.startsWith("https://") || public == null || local == public) {
            return origin in prefs.origins()
        }
        return localTrusted == origin
    }

    /** The status of Cratarr's health check at [url] within [ms]; null without an answer. An address of the app's that
     *  is sent on for good is kept as where it leads ([Prefs.moved]). Blocking. */
    fun status(context: Context, url: String, ms: Int = PUBLIC_MS, anyway: Boolean = false, session: Boolean = true): Int? = kept(context, url, ms, anyway, session).code

    /** Cratarr's health check at [url] within [ms], an address of the app's that is sent on for good kept as where it
     *  leads ([Prefs.moved]). Blocking. */
    private fun kept(context: Context, url: String, ms: Int = PUBLIC_MS, anyway: Boolean = false, session: Boolean = true): Health {
        val h = reach(context, url, ms, anyway, session = session)
        if (h.at != url && h.code != null) {
            Log.i(TAG, "$url moved to ${h.at}")
            Prefs(context).moved(url, h.at)
        }
        return h
    }

    /** Cratarr at an address as typed, as Finamp looks for its server: with the scheme typed, or else `https://` first
     *  and then `http://`. The address where Cratarr answers (null: none), and whether anything answered at all. Blocking. */
    fun find(context: Context, typed: String, ms: Int = PUBLIC_MS): Pair<String?, Boolean> {
        val t = typed.trim().trimEnd('/')
        var answered = false
        for (url in if ("://" in t) listOf(t) else listOf("https://$t", "http://$t")) {
            val h = reach(context, url, ms, anyway = true)
            if (h.cratarr) return h.at to true
            answered = answered || h.code != null
        }
        return null to answered
    }

    /** Whether a Cratarr answers at [url] (its health check) within [ms]. Blocking. */
    fun answers(context: Context, url: String, ms: Int = PUBLIC_MS): Boolean = status(context, url, ms) == 200

    /** Looks again which address answers, and uses it; the address in use after. Blocking. */
    fun check(context: Context): String? {
        val prefs = Prefs(context)
        val local = prefs.preferredLocal
        val public = prefs.publicAddress
        // The addresses as they are after asking: one that moved is kept as where it leads.
        val pick = if (local == null || public == null || local == public) {
            prefs.serverUrl?.let { status(context, it) }
            prefs.serverUrl
        } else {
            // Held back after a refusal there (no session yet, say), while still known as this app's Cratarr on this
            // network: the other address's session goes there, which ends the hold (0.12: one sign-in for both
            // addresses, the owner 2026-10-30). Still held, the network has not changed, so neither has what it is.
            val localOrigin = Prefs.originOf(local)
            if (localOrigin != null && localTrusted == localOrigin && Net.refused(context, local)) Sessions.toward(context, local)
            val held = Net.refused(context, local)
            // Both at once: away, the local one's silence and the public one's answer take no longer than the first.
            val l = asks.submit<Health> { kept(context, local, LOCAL_MS, session = false) }
            // The proxy's refusal is an answer too: there, the page asks for the sign-in.
            val r = asks.submit<Boolean> {
                val h = kept(context, public, PUBLIC_MS)
                // Over https the public address is the app's own Cratarr: its id is the one to know.
                if (h.cratarr && h.instance != null && h.at.startsWith("https://")) prefs.instance = h.instance
                // And the key the home address proves itself with, from the session there (0.19.3).
                learnHomeKey(context, h)
                h.code != null || Net.refused(context, public)
            }
            r.get()
            val own = provenOwn(context, prefs, l.get(), local)
            localTrusted = when {
                own -> localOrigin
                held && l.get().code == null -> localTrusted
                else -> null
            }
            if (!own && l.get().code != null) Log.w(TAG, "$local answers, but not as this app's Cratarr: not used")
            when {
                own -> prefs.preferredLocal
                r.get() -> prefs.publicAddress
                else -> prefs.serverUrl
            }
        }
        checked = SystemClock.elapsedRealtime()
        // Written down whenever it differs (an address just changed, too): who follows the address in use hears it.
        if (pick != prefs.inUse) {
            // The session goes along: the address taken into use gets the other's when it has none (0.12, as above).
            pick?.let { Sessions.toward(context, it) }
            Log.i(TAG, "now on $pick")
            LinkLog.add(context, "info", "playon", "address changed", "from" to prefs.inUse, "to" to pick)
            prefs.use(pick)
        }
        return pick
    }

    /** Settings' "Test both connections": each address's health check status (null: no answer), and whether each
     *  is set. Blocking. */
    fun test(context: Context): Triple<Boolean, Int?, Int?> {
        val prefs = Prefs(context)
        // The home address without the session: it has not proved itself here (0.19.3).
        val local = prefs.localAddress?.let { a -> asks.submit<Int?> { status(context, a, PUBLIC_MS, anyway = true, session = false) } }
        val public = prefs.publicAddress?.let { a -> asks.submit<Int?> { status(context, a, PUBLIC_MS, anyway = true) } }
        return Triple(local != null, local?.get(), public?.get())
    }

    /** Looks again in the background, after [delayMs]; a failure's call only every so often. [then] follows, the address settled. */
    fun checkSoon(context: Context, delayMs: Long = 0, failed: Boolean = false, then: (() -> Unit)? = null) {
        if (failed && SystemClock.elapsedRealtime() - checked < AGAIN_MS) return
        val app = context.applicationContext
        later.schedule({
            if (checking.compareAndSet(false, true)) {
                try {
                    check(app)
                } finally {
                    checking.set(false)
                }
            }
            then?.invoke()
        }, delayMs, TimeUnit.MILLISECONDS)
    }

    /** Follows the network: each time another one carries the app's traffic, or it goes, which address answers. */
    @Synchronized
    fun watch(context: Context) {
        if (watching) return
        watching = true
        val app = context.applicationContext
        app.getSystemService(ConnectivityManager::class.java)?.registerDefaultNetworkCallback(
            object : ConnectivityManager.NetworkCallback() {
                // Another network: the local address is no one's until it answers as the app's own Cratarr again.
                override fun onAvailable(network: Network) {
                    localTrusted = null
                    checkSoon(app, SETTLE_MS) { DeviceIndex.look(app); FreshStart.look(app) }
                }
                override fun onLost(network: Network) {
                    localTrusted = null
                    checkSoon(app, SETTLE_MS)
                }
            },
        )
    }

    /** [uri] on the address in use, when it was made for the other one (a track queued, or a download asked for, there). */
    fun rewrite(context: Context, uri: Uri): Uri {
        val prefs = Prefs(context)
        val now = prefs.serverUrl ?: return uri
        val other = listOfNotNull(prefs.localAddress, prefs.publicAddress).firstOrNull { it != now } ?: return uri
        val origin = Prefs.originOf(uri.toString()) ?: return uri
        if (origin != Prefs.originOf(other)) return uri
        val base = Uri.parse(now.trimEnd('/'))
        // The other address's own path (Cratarr under a sub-path) gives way to this one's.
        val otherPath = Uri.parse(other.trimEnd('/')).path.orEmpty()
        val rest = uri.encodedPath.orEmpty().removePrefix(otherPath)
        return uri.buildUpon()
            .scheme(base.scheme)
            .encodedAuthority(base.encodedAuthority)
            .encodedPath(base.encodedPath.orEmpty() + rest)
            .build()
    }
}
