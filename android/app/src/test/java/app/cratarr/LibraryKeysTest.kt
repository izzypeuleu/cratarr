package app.cratarr

import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** The rules as the device's tests read them, in place of the bridge (the JVM loads no native library): `own_folder`'s vectors
 *  (`cratarr/<digits>` names that folder, anything else none), and LI10's own version. */
object RulesStandIn : LibraryKeys.Rules {
    /** LI10's own version as the rules say it (`crates::LIBRARY_KEYS_STEP`): below every index version a device marked the step
     *  done at (TP9 to TP14's 2, 3 and 4), as the index went up after the step (TP12's labels, TP14's pictures). */
    override fun libraryKeysStep() = 1

    override fun ownFolder(key: String): Long? =
        key.removePrefix("cratarr/").takeIf { key.startsWith("cratarr/") && it.isNotEmpty() && it.all(Char::isDigit) }?.toLong()
}

/** LI10's one upgrade step on the device (TP9), against [RulesStandIn]. */
class LibraryKeysTest {
    private val rules = RulesStandIn

    /** The step is due while it was last done below LI10's own version: never done; then never again (changed by design, TP15:
     *  it was the engine's index version, so 0.17's "done at 1" was due). */
    @Test
    fun the_step_is_due_once_against_its_own_version() {
        assertTrue("never done", LibraryKeys.due(0, rules))
        assertFalse("done at its own", LibraryKeys.due(rules.libraryKeysStep(), rules))
    }

    /** TP15 (Visuals' flag on TP14): LI10's one step is due by its own version, never the engine's. The index going up after the
     *  step was done (the step done at its own 1; a device that stored TP12's 3 or TP14's 4) takes nothing
     *  again: the device's page prefs are never re-taken from the server. */
    @Test
    fun the_step_is_not_due_again_when_the_index_version_goes_up() {
        assertFalse("done at the step's own version, the index above it", LibraryKeys.due(rules.libraryKeysStep(), rules))
        assertFalse("done at TP12's index version", LibraryKeys.due(3, rules))
        assertFalse("done at TP14's index version", LibraryKeys.due(4, rules))
        assertTrue("never done", LibraryKeys.due(0, rules))
    }

    /** A device's switch held as 0.17's path keys is the server's, by ids, once taken up; the account's other page prefs stay. */
    @Test
    fun the_device_takes_up_the_servers_switch_by_ids() {
        val device = JSONObject().put("hiddenLibraries", JSONArray(listOf("cratarr//media/more", "jellyfin/abc"))).put("pinned", JSONArray(listOf("crate:7"))).toString()
        val answer = JSONObject().put("values", JSONObject().put("hidden_libraries", JSONObject().put("value", JSONArray(listOf("cratarr/3", "jellyfin/abc"))).put("changed", 5))).toString()
        val taken = JSONObject(LibraryKeys.takenUp(device, answer) ?: error("taken up"))
        assertEquals(listOf("cratarr/3", "jellyfin/abc"), (0 until taken.getJSONArray("hiddenLibraries").length()).map { taken.getJSONArray("hiddenLibraries").getString(it) })
        assertEquals("crate:7", taken.getJSONArray("pinned").getString(0))
        // No page prefs on the device yet: the switch alone.
        assertEquals("cratarr/3", JSONObject(LibraryKeys.takenUp(null, answer) ?: error("taken up")).getJSONArray("hiddenLibraries").getString(0))
        // The server holds no switch for the account: nothing to take up.
        assertNull(LibraryKeys.takenUp(device, JSONObject().put("values", JSONObject()).toString()))
    }

    /** A queue track's copy is a bare folder id ("3": the upgrade's queues.json, the page's copy's library, what the server's
     *  `from=` reads). One that names no folder of Cratarr's own (a 0.17 path, held from before the update) is no copy: it plays as
     *  for whoever asks. One by id stays (TP9b: TP9 dropped every real one). */
    @Test
    fun a_queue_tracks_stale_copy_is_no_copy() {
        assertEquals("a real copy, by its folder's id", "3", copyNamed(JSONObject().put("from", "3"), rules))
        assertEquals("0", copyNamed(JSONObject().put("from", "0"), rules))
        assertNull("0.17's path", copyNamed(JSONObject().put("from", "/media/in coming"), rules))
        assertNull("a 0.17 key", copyNamed(JSONObject().put("from", "cratarr//media/more"), rules))
        assertNull(copyNamed(JSONObject().put("from", ""), rules))
        assertNull(copyNamed(JSONObject(), rules))
    }
}
