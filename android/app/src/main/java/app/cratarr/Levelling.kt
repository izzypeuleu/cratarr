/*
 * Levelling (decision 0035): every track about as loud as the next, as ReplayGain does. Each track's gain comes from
 * Cratarr (`/api/track/{source}/{id}/gain`: its analysis, else its file's own tags): the album's while an album plays
 * in its own order (a quiet interlude stays quiet), the track's otherwise. Never past the track's peak (no clipping)
 * and never above full volume: the player can only lower. A track whose gain is not known gets a typical one, so it
 * does not stand out among levelled tracks. The rule is the players' one (rules::level through the bridge, SCENARIOS-TP18):
 * this file only asks for the gain and applies the answer. A level is decided at a track's start and held to its end
 * (LV1): a change to the queue around it waits for the next track. Applied as part of the player's volume.
 */
package app.cratarr

import android.content.Context
import android.os.Handler
import android.os.Looper
import android.util.Log
import androidx.media3.common.Player
import app.cratarr.rules.Level
import app.cratarr.rules.LevelNeighbour
import app.cratarr.rules.levelAlbumWise
import app.cratarr.rules.levelSwitchMs
import org.json.JSONObject
import java.util.concurrent.Executors
import kotlin.math.pow

/** A queue track's album, as the levelling rule takes it: none when it has none. */
internal fun levelAlbumOf(track: JSONObject): String? = track.text("album_id").ifEmpty { null }

/** A queue track as the levelling rule takes a neighbour: its album, and whether a lane put it there. */
internal fun levelNeighbourOf(track: JSONObject) = LevelNeighbour(levelAlbumOf(track), track.text("lane").isNotEmpty())

object Levelling {
    /** The players' levelling rule (rules::level); the JVM tests answer from shared/rules.json's rows instead. */
    interface Rules {
        /** A track's level from the server's answer (`trackDown`/`albumDown`, null: not measured or not asked), decided at its start. */
        fun level(trackDown: Double?, albumDown: Double?, albumWise: Boolean, typical: Boolean): Level

        /** Whether the playing track's album plays in its own order. */
        fun albumWise(album: String?, prev: LevelNeighbour?, next: LevelNeighbour?, shuffled: Boolean): Boolean

        /** Levelling switched on or off: how long the level glides (ms). */
        fun switchMs(): Long
    }

    /** The bridge's answers. */
    object Bridge : Rules {
        override fun level(trackDown: Double?, albumDown: Double?, albumWise: Boolean, typical: Boolean) =
            app.cratarr.rules.level(trackDown, albumDown, albumWise, typical)

        override fun albumWise(album: String?, prev: LevelNeighbour?, next: LevelNeighbour?, shuffled: Boolean) =
            levelAlbumWise(album, prev, next, shuffled)

        override fun switchMs() = levelSwitchMs().toLong()
    }

    /**
     * What decides a level, apart from Android (its player, prefs and asks): [follow] runs it, the JVM tests take it.
     * [decides] says whether a follow decides the level again: at a track's start, for a track not decided yet, or when the
     * device's choice for unknown tracks changed; never within a track for a change to the queue around it (LV1).
     */
    internal class Decider(val rules: Rules) {
        /** The track the level was decided for, and under which choice. Not its album order: that is read at its start only. */
        private data class Held(val key: String, val typical: Boolean)
        private var held: Held? = null

        /** Gains answered, by track (`source/id`). */
        val gains = Gains()

        fun decides(key: String, albumWise: Boolean, typical: Boolean, started: Boolean): Boolean {
            val now = Held(key, typical)
            val again = started || held != now
            held = now
            // [albumWise] is the queue's now; it counts only where this decides (LV1: the queue changing mid-track waits).
            return again
        }

        /** Whether the track decided for is still [key] under [typical] (an answer that comes late applies only then). */
        fun still(key: String, typical: Boolean): Boolean = held?.let { it.key == key && it.typical == typical } == true

        /** Levelling off, or a track levelling does not touch: the next one is decided anew. */
        fun forget() {
            held = null
        }

        /** The level from the server's answer: its `trackDown` and `albumDown`, a missing or null one not known (`{}`: the
         *  ask failed, L9). */
        fun level(answer: JSONObject, albumWise: Boolean, typical: Boolean): Level {
            fun down(key: String) = if (answer.isNull(key)) null else answer.optDouble(key, Double.NaN).takeUnless { it.isNaN() }
            return rules.level(down("trackDown"), down("albumDown"), albumWise, typical)
        }
    }

    /** Gains answered, the latest [most] by use. A failed ask is never kept: the track is asked again at its next start (LV5). */
    internal class Gains(private val most: Int = 1000) {
        private val kept = object : LinkedHashMap<String, JSONObject>(16, 0.75f, true) {
            override fun removeEldestEntry(eldest: MutableMap.MutableEntry<String, JSONObject>?) = size > most
        }

        operator fun get(key: String): JSONObject? = kept[key]

        /** The server's answer for [key]; null: the ask failed, nothing kept. */
        fun answered(key: String, answer: JSONObject?) {
            if (answer != null) kept[key] = answer
        }
    }

    private val decider = Decider(Bridge)

    /** The playing track's part of the volume (0 to 1). */
    @Volatile var factor = 1f
        private set

    /** Switching levelling on or off is never a hard edge (0.9.12, the owner): the track goes to its new level over the
     *  rule's switch time, even in dB. */
    private val switchMs by lazy { decider.rules.switchMs() }
    private var rampFrom = 1f
    private var rampTo = 1f
    private var rampAt = 0L
    private var rampApply: (() -> Unit)? = null
    private val ramper = object : Runnable {
        override fun run() {
            val t = ((android.os.SystemClock.elapsedRealtime() - rampAt).toFloat() / switchMs).coerceIn(0f, 1f)
            val eased = ((1 - kotlin.math.cos(Math.PI * t)) / 2).toFloat()
            val db = db(rampFrom) + (db(rampTo) - db(rampFrom)) * eased
            factor = if (t >= 1f) rampTo else 10f.pow(db / 20f)
            rampApply?.invoke()
            if (t < 1f) main.postDelayed(this, 16L)
        }
    }

    private fun db(f: Float): Float = 20f * kotlin.math.log10(f.coerceAtLeast(1e-4f))

    /** To [f]: eased over a second ([ramp]: the setting changed), else at once (another track). */
    private fun setFactor(f: Float, ramp: Boolean, apply: () -> Unit) {
        main.removeCallbacks(ramper)
        if (f == factor) return
        if (!ramp) {
            factor = f
            apply()
            return
        }
        rampFrom = factor
        rampTo = f
        rampAt = android.os.SystemClock.elapsedRealtime()
        rampApply = apply
        main.post(ramper)
    }

    /** What the playing track is turned down by, in dB (0 or less; 0 when off), as the rule shows it (1 decimal, LV2): the
     *  page shows it (0.9.8). */
    @Volatile var appliedDb = 0.0
        private set

    private val asks = Executors.newSingleThreadExecutor()
    private val main = Handler(Looper.getMainLooper())

    fun on(context: Context): Boolean = Prefs(context).levelling

    /**
     * The playing track, the queue around it or the setting changed: its level, then `apply` (main thread) to set the volume
     * again. [started]: a track starts (another one, or the same again), so its level is decided anew; otherwise it holds
     * (LV1), and only a track not decided yet or the device's choice changing decides.
     */
    fun follow(context: Context, player: Player, server: String?, apply: () -> Unit, ramp: Boolean = false, started: Boolean = false) {
        val track = player.currentMediaItem?.let(::trackOf)
        // The device's own music (decision 0052) has no gain from Cratarr.
        if (!on(context) || track == null || track.optString("source") == DeviceMusic.SOURCE) {
            decider.forget()
            appliedDb = 0.0
            setFactor(1f, ramp, apply)
            return
        }
        val key = "${track.optString("source")}/${track.optString("id")}"
        val albumWise = inAlbumOrder(context, player)
        // A track not measured (0.9.8, the page's This device › Player): typical, or left as it is.
        val typical = Prefs(context).levelUnknown != Prefs.LEVEL_UNTOUCHED
        if (!decider.decides(key, albumWise, typical, started)) return
        val known = decider.gains[key]
        if (known != null) {
            set(decider.level(known, albumWise, typical), apply, ramp)
            return
        }
        val base = server?.trimEnd('/') ?: return
        asks.execute {
            val g = ask(context, "$base/api/track/$key/gain")
            main.post {
                decider.gains.answered(key, g)
                // Still that track: a failed ask plays it as a track not measured, and asks again at its next start (LV5).
                if (decider.still(key, typical)) set(decider.level(g ?: JSONObject(), albumWise, typical), apply, ramp)
            }
        }
    }

    private fun set(level: Level, apply: () -> Unit, ramp: Boolean) {
        appliedDb = level.shownDb
        setFactor(level.factor.toFloat(), ramp, apply)
    }

    /** Whether the playing track's album plays in its own order, by the rule: its queue neighbours, unshuffled. */
    private fun inAlbumOrder(context: Context, player: Player): Boolean {
        fun at(j: Int) = if (j in 0 until player.mediaItemCount) trackOf(player.getMediaItemAt(j)) else null
        fun neighbour(j: Int) = at(j)?.let(::levelNeighbourOf)
        val i = player.currentMediaItemIndex
        val album = at(i)?.let(::levelAlbumOf)
        return decider.rules.albumWise(album, neighbour(i - 1), neighbour(i + 1), Prefs(context).shuffled)
    }

    private fun ask(context: Context, url: String): JSONObject? = try {
        val c = Net.open(context, url)
        c.connectTimeout = 4_000
        c.readTimeout = 4_000
        val text = if (Net.code(context, c) in 200..299) c.inputStream.bufferedReader().use { it.readText() } else null
        c.disconnect()
        text?.let { JSONObject(it) }
    } catch (e: Exception) {
        Log.w("CratarrLevelling", "gain: ${e.message}")
        null
    }
}
