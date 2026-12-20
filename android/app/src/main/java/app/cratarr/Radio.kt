/*
 * Cratarr's own (decision 0036, amended: Radio and Autoplay apart, as Symfonium's). Both are kept by this device's
 * player, which alone knows when a track starts and how many are left, offline too.
 * - Radio inserts: while on, each of the queue's own tracks (no lane) that starts playing gets about five tracks like it
 *   right after it and its run of tracks added by hand, in the "radio" lane; off drops those not yet played.
 * - Autoplay appends: when fewer than three tracks are left ahead, the next five by its mode (lane "autoplay"). Stop
 *   drops those not yet played. (Its Restart, the queue's own tracks again, is no more: the owner, 2026-10-24.)
 * Cratarr's scorer chooses (`POST /api/radio/next`); without a connection this device answers for itself, by the same rules, among
 * what plays here ([DeviceAnswers]), with no notice of what cannot. With nothing kept to answer from, its downloads. When to ask and
 * where what comes goes are the rules crate's too: Kotlin holds no decisions. Autoplay and repeat all exclude each other; radio lives
 * with both.
 */
package app.cratarr

import android.content.Context
import android.os.Handler
import android.os.Looper
import android.util.Log
import androidx.media3.common.MediaItem
import androidx.media3.common.Player
import app.cratarr.rules.KeptPick
import app.cratarr.rules.QueueLane
import app.cratarr.rules.autoplayBatch
import app.cratarr.rules.autoplayDue
import app.cratarr.rules.picksFromKept
import app.cratarr.rules.radioPlace
import org.json.JSONArray
import org.json.JSONObject
import java.util.concurrent.Executors
import kotlin.random.Random

/** A queue's lanes as the rules crate names them. */
internal fun laneOf(track: JSONObject?): QueueLane = when (track?.optString("lane")) {
    "next" -> QueueLane.NEXT
    "last" -> QueueLane.LAST
    "radio" -> QueueLane.RADIO
    "autoplay" -> QueueLane.AUTOPLAY
    else -> QueueLane.OWN
}

/** What both ask of Cratarr, and how they choose without it. */
private object Scorer {
    const val TAG = "CratarrRadio"
    val asks = Executors.newSingleThreadExecutor()
    val main = Handler(Looper.getMainLooper())

    /** Cratarr's choice, with why where it found nothing; null without an answer (offline). */
    fun ask(context: Context, server: String, body: JSONObject): Answer? = try {
        val c = Net.open(context, "${server.trimEnd('/')}/api/radio/next")
        c.requestMethod = "POST"
        c.connectTimeout = 5_000
        c.readTimeout = 15_000
        c.doOutput = true
        c.setRequestProperty("Content-Type", "application/json")
        c.outputStream.use { it.write(body.toString().toByteArray(Charsets.UTF_8)) }
        val ok = Net.code(context, c) in 200..299
        val text = if (ok) c.inputStream.bufferedReader().use { it.readText() } else null
        c.disconnect()
        Answer.of(text, "cratarr")
    } catch (e: Exception) {
        Log.w(TAG, "radio: ${e.message}")
        null
    }

    /** Cratarr's own library, the one a device holds. */
    private const val CRATARR = "cratarr"

    private fun keyOf(track: JSONObject) = "${track.optString("source")}/${track.optString("id")}"

    /** Without a connection: what this device answers for `ask` among what plays here; with nothing kept to answer from, of the downloads
     *  not in the queue, `artists` first (`any`: in any order), at most `count`, in `lane`. No rules library: it cannot choose. */
    fun offline(context: Context, ask: JSONObject, queue: List<JSONObject>, artists: Set<String>, any: Boolean, count: Int, lane: String): Answer {
        val downloaded = Downloads.list(context).optJSONArray("tracks") ?: JSONArray()
        val kept = (0 until downloaded.length())
            .mapNotNull { downloaded.optJSONObject(it) }
            .filter { it.optJSONObject("download")?.optString("state") == "done" }
        return try {
            val here = kept.filter { it.optString("source") == CRATARR }.map { it.optString("id") }
            Answer.of(DeviceAnswers.pick(context, ask, here), "offline") ?: run {
                val picks = picksFromKept(kept.map { KeptPick(keyOf(it), it.optString("artist").ifEmpty { null }) }, queue.map(::keyOf), artists.toList(), any, count.toUInt(), Random.nextLong(Long.MAX_VALUE shr 11).toULong())
                Answer.of(JSONArray(picks.map { JSONObject(kept[it.toInt()].toString()).apply { remove("download"); remove("added"); remove("entry"); remove("n"); remove("asked_by"); put("lane", lane) } }), "offline")
            }
        } catch (e: LinkageError) {
            Log.w(TAG, "radio: no rules library: $e")
            Answer.noRules()
        }
    }

    fun tracksOf(player: Player) = (0 until player.mediaItemCount).mapNotNull { trackOf(player.getMediaItemAt(it)) }

    /** Drops the tracks of `lane` still to come. */
    fun dropAhead(player: Player, lane: String) {
        for (i in player.mediaItemCount - 1 downTo player.currentMediaItemIndex + 1) {
            if (trackOf(player.getMediaItemAt(i))?.optString("lane") == lane) player.removeMediaItem(i)
        }
    }
}

/**
 * Ignore favourites (decision 0036, amended; the owner's): Radio's inserts and Autoplay's picks leave out every track the
 * owner hearted (Cratarr's scorer does, told with each ask; without a connection the downloads are chosen from as they
 * are). Changed, both lanes' tracks still to come go, and both choose anew: the prefs' change tells the service.
 */
object SkipFavourites {
    fun on(context: Context): Boolean = Prefs(context).skipFavourites

    fun set(context: Context, player: Player, on: Boolean) {
        val prefs = Prefs(context)
        if (prefs.skipFavourites == on) return
        Scorer.dropAhead(player, Radio.LANE)
        Scorer.dropAhead(player, Autoplay.LANE)
        Radio.forget()
        prefs.skipFavourites = on
    }
}

object Radio {
    const val LANE = "radio"
    /** Inserts after each own track unless told; at most [MAX]. */
    const val COUNT = 5
    const val MAX = 10
    /** What its tracks are like: the track (the first, the default), its artist, its era. */
    val BYS = listOf("track", "artist", "era")

    /** The playing track's turn: asked once, an empty answer said once and kept while it plays (SCENARIOS-RD1 RD1.3). */
    internal val turn = Turn(LANE)

    fun on(context: Context): Boolean = Prefs(context).radioOn

    /** On or off, with what its tracks are like and how many (left out: as they were). Another choice while on drops
     *  the inserts still to come; the playing track gets new ones (the prefs' change says so to the service). */
    fun set(context: Context, player: Player, on: Boolean, by: String? = null, count: Int? = null) {
        val prefs = Prefs(context)
        val was = Triple(prefs.radioOn, prefs.radioBy, prefs.radioCount)
        by?.takeIf { it in BYS }?.let { prefs.radioBy = it }
        count?.let { prefs.radioCount = it }
        prefs.radioOn = on
        val other = (was.second to was.third) != (prefs.radioBy to prefs.radioCount)
        if (!on || (was.first && other)) Scorer.dropAhead(player, LANE)
        // A setting's change takes the mark off, as the page's `setRadio` does: the playing track is asked once anew.
        if (was != Triple(prefs.radioOn, prefs.radioBy, prefs.radioCount)) turn.forget()
    }

    /** The playing track asked for no more: it gets its inserts anew. */
    fun forget() {
        turn.forget()
    }

    /** As reports and the page say it. */
    fun by(context: Context): String = Prefs(context).radioBy

    fun count(context: Context): Int = Prefs(context).radioCount

    /** A `radio` op or command. One with a mode, seed or bound is the older shape: Autoplay (decision 0036, amended);
     *  else Radio alone (off leaves Autoplay be). */
    fun command(context: Context, player: Player, m: JSONObject) {
        if (m.has("mode") || m.has("seed") || m.has("within")) {
            val old = m.optString("mode")
            val mode = when (old) {
                "", "null", "continuous", "album_mix", "reshuffle" -> "similar"
                else -> old
            }
            val fields = JSONObject(m.toString()).put("mode", if (m.optBoolean("on")) mode else "stop")
            if (old == "album_mix") fields.put("albums", true)
            if (old == "reshuffle") fields.put("restart", true)
            Autoplay.command(context, player, fields)
            return
        }
        val count = if (m.has("count") && !m.isNull("count")) m.optInt("count") else null
        set(context, player, m.optBoolean("on"), m.optString("by").takeIf { it in BYS }, count)
    }

    /** With radio on, the playing track one of the queue's own: tracks like it after it and its hand-added run, unless
     *  they are there already (a seek, a replay, a report). Called on the main thread. */
    fun insert(context: Context, player: Player, server: String?, locate: (MediaItem) -> MediaItem) {
        // Not for the device's own music (decision 0052); a server's mode (decision 0098) has that server's own mix.
        val mode = Prefs(context).mode
        if (!on(context) || mode == Prefs.MODE_DEVICE) return
        val mix = mode.takeIf { it.startsWith(Servers.MODE_PREFIX) }
        val c = player.currentMediaItemIndex
        val count = player.mediaItemCount
        if (c < 0 || c >= count) return
        val playing = trackOf(player.getMediaItemAt(c)) ?: return
        val key = playing.optString("entry").ifEmpty { "$c" }
        if (placeFor(player) == null || !turn.asks(key)) return
        val queue = Scorer.tracksOf(player)
        val (by, n) = by(context) to count(context)
        val skip = SkipFavourites.on(context)
        val ask = JSONObject()
            .put("mode", LANE)
            .put("by", by)
            .put("skip_favourites", skip)
            .put("seed", JSONArray(listOf(playing.optString("id"))))
            .put("exclude", JSONArray(queue.map { it.optString("id") }))
            .put("last", playing.optString("id"))
            .put("count", n)
        val app = context.applicationContext
        val track = trackKey(playing) ?: key
        Scorer.asks.execute {
            val artists = setOfNotNull(playing.optString("artist").takeIf { it.isNotEmpty() })
            val got = if (mix != null) {
                Answer.of(Servers.mix(app, mix, playing.optString("id"), n, queue.map { it.optString("id") }.toSet(), LANE), "mix")
            } else {
                server?.let { Scorer.ask(app, it, ask) } ?: Scorer.offline(app, ask, queue, artists, false, n, LANE)
            }
            Scorer.main.post {
                // Still on as asked, still that track: else it says nothing (RD1.2's late answer).
                val now = player.currentMediaItem?.let(::trackOf)?.optString("entry")?.ifEmpty { null } ?: "${player.currentMediaItemIndex}"
                val current = on(app) && by(app) == by && count(app) == n && SkipFavourites.on(app) == skip && now == key
                // Being prepared: asked again quietly on the backoff, while it is still that track (no notice, no line).
                if (got.preparing) {
                    turn.notYet(key)
                    if (current) Scorer.main.postDelayed({ insert(app, player, server, locate) }, Answer.PREPARING_MS)
                    return@post
                }
                if (turn.answered(key, current, got, track)) Said.line(app, "radio", got, "track" to track, "by" to by, "count" to n)
                if (!current || got.tracks.length() == 0) return@post
                val at = placeFor(player) ?: return@post
                player.addMediaItems(at, mediaItems(got.tracks).map(locate))
            }
        }
    }

    /** Where the playing track's inserts go; null where none do. */
    private fun placeFor(player: Player): Int? = try {
        radioPlace((0 until player.mediaItemCount).map { laneOf(trackOf(player.getMediaItemAt(it))) }, player.currentMediaItemIndex.toUInt())?.toInt()
    } catch (e: LinkageError) {
        null
    }
}

object Autoplay {
    const val LANE = "autoplay"

    /** On with its mode (similar, artist, era, random, taste), whole albums, restarting playlists, its seed (empty: the
     *  queue's own tracks) and what it stays inside (decision 0094: the server's `{kind, …}`, kept as its JSON text);
     *  null: off ("stop"). */
    data class State(val mode: String, val albums: Boolean, val restart: Boolean, val seed: List<String>, val within: String?)

    @Volatile private var filling = false

    /** The turn of the playing track, the queue and Autoplay as they stand: an empty answer is not asked again while they do (RD1). */
    internal val turn = Turn(LANE)

    fun get(context: Context): State? = Prefs(context).autoplay

    /** On, as `state`, or off (null: its tracks to come go). On turns repeat all off. */
    fun set(context: Context, player: Player, state: State?) {
        Prefs(context).autoplay = state
        turn.forget()
        if (state == null) {
            Scorer.dropAhead(player, LANE)
            return
        }
        if (Repeat.mode(context) == Repeat.ALL) Repeat.set(context, player, Repeat.OFF) { it }
    }

    /** An `autoplay` op or command: `mode` ("stop": off), `albums`, `restart`, `seed`, `within` (null: beyond what it
     *  stayed inside); what is left out stays. Another mode drops what the old one chose. */
    fun command(context: Context, player: Player, m: JSONObject) {
        val mode = m.optString("mode").takeIf { it.isNotEmpty() && it != "null" }
        if (mode == "stop") return set(context, player, null)
        val was = get(context)
        val seed = m.optJSONArray("seed")?.let { a -> (0 until a.length()).map { a.optString(it) }.filter { it.isNotEmpty() } }
        val within = when {
            !m.has("within") -> was?.within
            m.isNull("within") -> null
            else -> m.optJSONObject("within")?.toString()
        }
        val next = State(
            mode ?: was?.mode ?: "similar",
            if (m.has("albums")) m.optBoolean("albums") else was?.albums ?: false,
            if (m.has("restart")) m.optBoolean("restart") else was?.restart ?: false,
            seed ?: was?.seed ?: emptyList(),
            within,
        )
        if (was != null && (next.mode != was.mode || next.albums != was.albums || next.within != was.within)) Scorer.dropAhead(player, LANE)
        set(context, player, next)
    }

    /** Something new plays (`tracks`): Autoplay stays on, its seed and bound cleared unless every track is its own
     *  ("Start radio" plays its first tracks in its lane). */
    fun newPlay(context: Context, tracks: JSONArray?) {
        val a = get(context) ?: return
        val all = tracks != null && tracks.length() > 0 && (0 until tracks.length()).all { tracks.optJSONObject(it)?.optString("lane") == LANE }
        if (!all && (a.seed.isNotEmpty() || a.within != null)) Prefs(context).autoplay = a.copy(seed = emptyList(), within = null)
    }

    /** For a report: `{mode, albums, restart, seed, within}`, or null while off. */
    fun json(context: Context): Any {
        val a = get(context) ?: return JSONObject.NULL
        return JSONObject().put("mode", a.mode).put("albums", a.albums).put("restart", a.restart).put("seed", JSONArray(a.seed)).put("within", a.within?.let { JSONObject(it) } ?: JSONObject.NULL)
    }

    /** With Autoplay on and fewer than three tracks ahead: the next ones by its mode, appended. Called on the main
     *  thread. */
    fun fill(context: Context, player: Player, server: String?, locate: (MediaItem) -> MediaItem) {
        val a = get(context) ?: return
        // Not for the device's own music; a server's mode has that server's own mix, from the track that plays.
        val mode = Prefs(context).mode
        if (mode == Prefs.MODE_DEVICE) return
        val mix = mode.takeIf { it.startsWith(Servers.MODE_PREFIX) }
        val count = player.mediaItemCount
        val c = player.currentMediaItemIndex
        if (filling || c < 0) return
        val batch = try {
            if (!autoplayDue(count.toUInt(), c.toUInt())) return
            autoplayBatch().toInt()
        } catch (e: LinkageError) {
            return
        }
        val queue = Scorer.tracksOf(player)
        val own = queue.filter { it.optString("lane").isEmpty() }
        val playing = queue.getOrNull(c)
        val skip = SkipFavourites.on(context)
        val ask = JSONObject()
            .put("mode", a.mode)
            .put("skip_favourites", skip)
            .put("albums", a.albums)
            .put("seed", JSONArray(a.seed.ifEmpty { own.map { it.optString("id") } }))
            .put("within", a.within?.let { JSONObject(it) } ?: JSONObject.NULL)
            .put("exclude", JSONArray(queue.map { it.optString("id") }))
            .put("last", playing?.optString("id") ?: JSONObject.NULL)
            .put("count", batch)
        val key = Turn.autoplayKey(playing?.optString("entry")?.ifEmpty { null } ?: "$c", queue.map { it.optString("id") }, ask.toString(), skip)
        if (!turn.asks(key)) return
        val track = trackKey(playing) ?: key
        val app = context.applicationContext
        val who = Who.current(app)
        filling = true
        Scorer.asks.execute {
            val artists = buildSet {
                playing?.optString("artist")?.takeIf { it.isNotEmpty() }?.let(::add)
                for (t in queue) if (t.optString("id") in a.seed) t.optString("artist").takeIf { it.isNotEmpty() }?.let(::add)
            }
            val got = if (mix != null) {
                val from = playing?.optString("id")?.ifEmpty { null } ?: own.lastOrNull()?.optString("id")
                Answer.of(from?.let { Servers.mix(app, mix, it, batch, queue.map { t -> t.optString("id") }.toSet(), LANE) } ?: JSONArray(), "mix")
            } else {
                server?.let { Scorer.ask(app, it, ask) } ?: Scorer.offline(app, ask, queue, artists, a.mode == "random", batch, LANE)
            }
            Scorer.main.post {
                filling = false
                // Asked for another's queue: its own account's asks for itself (another queue: another turn).
                if (Who.current(app) != who) return@post
                val current = get(app) == a && SkipFavourites.on(app) == skip
                // Being prepared: asked again quietly on the backoff (no notice, no line).
                if (got.preparing) {
                    turn.notYet(key)
                    if (current) Scorer.main.postDelayed({ fill(app, player, server, locate) }, Answer.PREPARING_MS)
                    return@post
                }
                if (turn.answered(key, current, got, track)) Said.line(app, "autoplay", got, "track" to track, "mode" to a.mode, "count" to batch)
                // Off meanwhile, or asked before favourites were ignored (or no longer): what came is not wanted.
                if (get(app) == null || SkipFavourites.on(app) != skip || got.tracks.length() == 0) {
                    if (SkipFavourites.on(app) != skip) fill(app, player, server, locate)
                    return@post
                }
                player.addMediaItems(mediaItems(got.tracks).map(locate))
            }
        }
    }
}

/** What Cratarr, a server's mix or this device answered for a lane: its tracks, why where there are none (SCENARIOS-RD1: the rules'
 *  word, `rules::radio::nothing_why`, never worked out here), and where it came from (`cratarr`, `mix`, `offline`). */
internal class Answer(val tracks: JSONArray, val why: String?, val from: String, val preparing: Boolean = false) {
    companion object {
        /** How long a "being prepared" answer waits before it is asked again (SCENARIOS-S3.1), as the page's look-again backoff. */
        const val PREPARING_MS = 4_000L

        /** No rule says why (a server's mix, the downloads): the listener still learns nothing came (Q-RD1-2's ruling). */
        const val UNKNOWN = "unknown"

        /** This device has no rules library, so it cannot choose offline (Q-RD1-4): a notice of its own, not a rules reason. */
        const val NO_RULES = "no_rules"

        /** An answer's JSON as Cratarr and this device's rules give it (`{tracks, why?}`); null for none. */
        fun of(text: String?, from: String): Answer? = text?.let { JSONObject(it) }?.let { o ->
            // Being prepared (SCENARIOS-S3.1, a fresh server): not yet, never "nothing found"; asked again on the backoff.
            if (o.optBoolean("preparing") && !o.has("tracks")) return@let Answer(JSONArray(), null, from, preparing = true)
            val tracks = o.optJSONArray("tracks") ?: JSONArray()
            Answer(tracks, if (tracks.length() == 0) (o.opt("why") as? String)?.ifEmpty { null } ?: UNKNOWN else null, from)
        }

        /** A source's tracks with no rule of its own (a server's mix, the downloads). */
        fun of(tracks: JSONArray, from: String) = Answer(tracks, if (tracks.length() == 0) UNKNOWN else null, from)

        /** This device with no rules library. */
        fun noRules() = Answer(JSONArray(), NO_RULES, "offline")
    }
}

/**
 * One lane's asks for the playing track's turn (SCENARIOS-RD1 RD1.3), as the page keeps its marks: asked once; an empty answer keeps
 * its mark, so nothing asks again while that turn stands (Radio.kt:207 cleared it, and every queue change asked again), and stands in
 * the reports as its `notice` while its track plays. An answer with tracks, or one that comes late, lets the mark go. A setting's
 * change forgets both.
 */
internal class Turn(private val what: String) {
    class Notice(val what: String, val why: String, val track: String)

    @Volatile private var mark: String? = null
    @Volatile private var notice: Notice? = null

    /** Whether to ask for `key`'s turn: once, marked as asked. Another turn's word no longer stands. */
    @Synchronized fun asks(key: String): Boolean {
        if (mark == key) return false
        mark = key
        notice = null
        return true
    }

    /** `key`'s answer, `current` while it is still that turn as asked. True where it found nothing: said once, the caller's line. */
    @Synchronized fun answered(key: String, current: Boolean, answer: Answer, track: String): Boolean {
        if (!current || answer.tracks.length() > 0) {
            if (mark == key) mark = null
            return false
        }
        notice = Notice(what, answer.why ?: Answer.UNKNOWN, track)
        return true
    }

    @Synchronized fun forget() {
        mark = null
        notice = null
    }

    /** `key`'s answer was "being prepared" (SCENARIOS-S3.1): not an answer; its mark goes, so it is asked again, and nothing is said. */
    @Synchronized fun notYet(key: String) {
        if (mark == key) mark = null
    }

    /** Its word for a report, while its track plays. */
    fun notice(playing: String?): Notice? = notice?.takeIf { it.track == playing }

    companion object {
        /** Autoplay's turn: the playing entry, the queue, its setting and Ignore favourites (Q-RD1-3: not asked again while they stand). */
        fun autoplayKey(entry: String, queue: List<String>, autoplay: String, skip: Boolean) = "$entry|${queue.joinToString(",")}|$autoplay|$skip"
    }
}

/** A track's key as the page has it (`source/id/entry`): what a notice names. */
internal fun trackKey(track: JSONObject?): String? = track?.let { "${it.optString("source")}/${it.optString("id")}/${it.optString("entry")}" }

/** The reports' `notice` (RD1.4: `{what, why, track}` while it stands, else null): Radio's for the playing track, else Autoplay's. */
internal object Said {
    fun json(playing: String?): Any = (Radio.turn.notice(playing) ?: Autoplay.turn.notice(playing))
        ?.let { JSONObject().put("what", it.what).put("why", it.why).put("track", it.track) } ?: JSONObject.NULL

    /** The one line, in the device log to Cratarr (RD1.3): what found nothing, why, from where, with the lane's own fields. A device
     *  that cannot choose is an error (Q-RD1-4). */
    fun line(app: Context, what: String, answer: Answer, vararg fields: Pair<String, Any?>) {
        if (answer.why == Answer.NO_RULES) {
            LinkLog.add(app, "error", "playback", "$what cannot choose offline", "from" to answer.from, *fields)
        } else {
            LinkLog.add(app, "warn", "playback", "$what found nothing", "why" to answer.why, "from" to answer.from, *fields)
        }
    }
}
