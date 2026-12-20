package app.cratarr

import org.json.JSONArray
import org.json.JSONObject

/**
 * SCENARIOS-PF PF11: a play the app cannot start says so. The page shows the line and logs it (lib/didNotStart): the app
 * reports why in its `notStarted` part, `{seq, reason, why, track}`, one per play (its `seq`), until a play starts.
 */
internal object NotStarted {
    /** [reason]: one of SCENARIOS-PF's codes (app, player-error, stream-unreached, stream-refused); [name]: the play's own, where
     *  the app knows it (a play from Cratarr), with its [record] (the queue's id), else the page names the play it was starting. */
    data class Said(val seq: Int, val reason: String, val why: String, val track: String?, val name: String? = null, val record: String? = null)

    @Volatile
    var now: Said? = null
        private set
    private var seq = 0

    /** A play handed to the player that has not sounded yet: its first track failing is a play that did not start (PF7, PF4). */
    @Volatile
    var pending = false
        private set

    /** Told when a play did not start: the page hears it in a report at once (MainActivity). */
    @Volatile
    var onChange: (() -> Unit)? = null

    /** A play that did not start, and why: reported to the page. */
    @Synchronized
    fun say(reason: String, why: String, track: String?, name: String? = null, record: String? = null) {
        now = Said(++seq, reason, why, track, name, record)
        onChange?.invoke()
    }

    /** A play handed to the player: nothing said of it yet. */
    fun begin() {
        now = null
        pending = true
    }

    /** A play that sounds: nothing to say, and a hold's line goes (PF4: never "did not start" over music). */
    fun started() {
        pending = false
        if (now?.reason == "stream-unreached") {
            now = null
            onChange?.invoke()
        }
    }

    /** A play the app could not start, or a play that started (null). */
    fun clear() {
        now = null
    }

    /** The reports' `notStarted` part: the play that did not start, while no other has; else null. */
    fun json(): Any = now?.let {
        JSONObject().put("seq", it.seq).put("reason", it.reason).put("why", it.why).put("track", it.track ?: JSONObject.NULL)
            .put("name", it.name ?: JSONObject.NULL).put("record", it.record ?: JSONObject.NULL)
    } ?: JSONObject.NULL

    /** The report the page gets where the app has no player to report (its service never connected): nothing plays, and this. */
    fun alone(): JSONObject = JSONObject().put("type", "player").put("index", -1).put("paused", true).put("notStarted", json())
}

/** PF7/PF4: a play's first track failing, by the service's action, as `reason to why`; null where nothing is said (a skip: the
 *  next may start). */
internal fun firstFailed(action: String, code: String): Pair<String, String>? = when (action) {
    "hold" -> "stream-unreached" to "Cratarr did not answer"
    "stop" -> "player-error" to code
    "wait for sign-in" -> "stream-refused" to "Cratarr asks to sign in again"
    else -> null
}

/** PF11: why PagePlayer cannot hand on a play wanting mode [want] (the app in [mode]); null where it goes on (as it is, or after
 *  the switch). */
internal fun refusedPlay(want: String?, mode: String, deviceAllowed: Boolean, serverKnown: Boolean, switched: Boolean): String? = when {
    want == null || want == mode -> null
    want == Prefs.MODE_DEVICE && !deviceAllowed -> "music on this device is not allowed"
    want.startsWith(Servers.MODE_PREFIX) && !serverKnown -> "its server is no longer set up here"
    switched -> "it could not switch to the play's mode"
    else -> null
}

/**
 * The tracks of a play the app plays in [mode] (never both modes in one queue, decision 0052), and why none where none is left
 * (PF11): an empty play, or one of another mode's tracks only.
 */
internal fun playable(tracks: JSONArray?, mode: String): Pair<JSONArray, String?> {
    val out = JSONArray()
    for (i in 0 until (tracks?.length() ?: 0)) {
        val t = tracks?.optJSONObject(i) ?: continue
        if (Prefs.modeOfSource(t.optString("source")) == mode) out.put(t)
    }
    val why = when {
        (tracks?.length() ?: 0) == 0 -> "it has no tracks"
        out.length() == 0 -> "none of its tracks play in this mode"
        else -> null
    }
    return out to why
}

/**
 * Where a play from the page starts in what of it plays (the 12-10 audit's Android 11), and from where in that track. The
 * page's [index] is a place in its own list, of which the app plays this [mode]'s tracks ([playable]) that it can name
 * ([named]): the tapped track's place among those, at the page's [position]; where it was dropped, the next one after it
 * (the last, where none follows), from its start.
 */
internal fun pageStart(tracks: JSONArray?, index: Int, position: Long, mode: String): Pair<Int, Long> {
    var before = 0
    var plays = 0
    var tapped = false
    for (i in 0 until (tracks?.length() ?: 0)) {
        val t = tracks?.optJSONObject(i) ?: continue
        if (Prefs.modeOfSource(t.optString("source")) != mode || !named(t)) continue
        if (i < index) before++
        if (i == index) tapped = true
        plays++
    }
    return before.coerceAtMost(maxOf(plays - 1, 0)) to if (tapped) position else 0L
}
