package app.cratarr

import org.json.JSONObject

/**
 * LI10 on the device (CU17: a library is its folder's id for life, `cratarr/<n>`; 0.17 keyed Cratarr's own libraries by their
 * path). The one upgrade step, never a second reading path:
 * - the libraries switched off (the page's `hiddenLibraries`, sent as `without` by [Kept]) are taken once from the server, which
 *   turned its own copy of them into ids at its step (`library_keys_to_ids`), so a device holding 0.17's path keys switches off
 *   what its person switched off before the page is next opened;
 * - a queue track's copy (`from`, [copyNamed]) that names no folder of Cratarr's own is no copy (`crates::own_folder`).
 * Kotlin decides nothing a rule can: which keys name a folder is the rules' (`own_folder`), and the step is due while it was
 * last done below LI10's own version (`library_keys_step`), never by the index's version (TP15: an index bump took the device's
 * page prefs from the server again) and never a version written here.
 */
object LibraryKeys {
    /** What the rules answer here: the bridge, or a test's stand-in. */
    interface Rules {
        /** LI10's own version: the step is done once at it, whatever the index's version. */
        fun libraryKeysStep(): Int

        /** The catalogue folder a library key of Cratarr's own names; null for any other key, or a 0.17 path. */
        fun ownFolder(key: String): Long?
    }

    /** The bridge's answers. */
    object Bridge : Rules {
        override fun libraryKeysStep() = app.cratarr.rules.libraryKeysStep().toInt()

        override fun ownFolder(key: String): Long? = app.cratarr.rules.ownFolder(key)
    }

    /** Whether the one step is due: last done below LI10's own version (never done: 0). A device that marked it done at an index
     *  version (TP9 to TP14 kept the engine's) did it: every such version is at least the step's. */
    fun due(doneAt: Int, rules: Rules): Boolean = doneAt < rules.libraryKeysStep()

    /**
     * The device's page prefs of an account ([devicePrefs], its `cratarr-prefs<who>`) with the server's `hidden_libraries` (from
     * [serverAnswer], `GET /api/me/preferences`'s `{values: {<key>: {value, changed}}}`) in place of its `hiddenLibraries`, the rest
     * kept. Null: the server holds no switch for the account, so there is nothing to take up.
     */
    fun takenUp(devicePrefs: String?, serverAnswer: String): String? {
        val switch = JSONObject(serverAnswer).optJSONObject("values")?.optJSONObject("hidden_libraries")?.optJSONArray("value") ?: return null
        val prefs = devicePrefs?.let { runCatching { JSONObject(it) }.getOrNull() } ?: JSONObject()
        return prefs.put("hiddenLibraries", switch).toString()
    }

    /**
     * The step, for the account signed in on [server], where it is due ([due]): its switch taken from the server ([takenUp]) into
     * the device's page prefs, and the step marked done at LI10's own version. Offline or refused: tried again at the next
     * call. Blocking (Kept's background thread, before it sends `without`).
     */
    fun takeUp(app: android.content.Context, server: String, rules: Rules = Bridge) {
        val prefs = Prefs(app)
        val who = Who.current(app)
        if (who.isEmpty() || !due(prefs.libraryKeysAt(who), rules)) return
        val answer = try {
            val c = Net.open(app, "$server/api/me/preferences")
            c.connectTimeout = 10_000
            c.readTimeout = 30_000
            if (Net.code(app, c) != 200) return
            c.inputStream.bufferedReader().readText()
        } catch (e: Exception) {
            android.util.Log.i("LibraryKeys", "the libraries switched off not taken up now: ${e.message}")
            return
        }
        takenUp(prefs.pagePrefsOf(who), answer)?.let { prefs.keepPagePrefsOf(who, it) }
        prefs.keepLibraryKeysAt(who, rules.libraryKeysStep())
    }
}
