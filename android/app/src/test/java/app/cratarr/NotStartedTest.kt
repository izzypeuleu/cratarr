package app.cratarr

import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

/**
 * SCENARIOS-PF PF11 (the owner, 2026-12-06: records spun and stopped with no word, no play reaching Cratarr): a play
 * the app is handed and cannot start says why, and plays nothing; the page shows the line with the record and logs it. Red first:
 * a play left with no tracks went into the player as an empty queue, nothing said.
 */
class NotStartedTest {
    private fun track(source: String, id: String): JSONObject = JSONObject().put("source", source).put("id", id)

    @Test
    fun a_play_of_another_modes_tracks_only_says_why_and_plays_nothing() {
        val (kept, why) = playable(JSONArray().put(track("cratarr", "tr-1")).put(track("cratarr", "tr-2")), Prefs.MODE_DEVICE)
        assertEquals(0, kept.length())
        assertEquals("none of its tracks play in this mode", why)
    }

    @Test
    fun an_empty_play_says_it_has_no_tracks() {
        val (kept, why) = playable(JSONArray(), Prefs.MODE_CRATARR)
        assertEquals(0, kept.length())
        assertEquals("it has no tracks", why)
    }

    @Test
    fun this_modes_tracks_play_and_nothing_is_said() {
        val (kept, why) = playable(JSONArray().put(track("cratarr", "tr-1")).put(track(DeviceMusic.SOURCE, "7")), Prefs.MODE_CRATARR)
        assertEquals(1, kept.length())
        assertEquals("tr-1", kept.getJSONObject(0).getString("id"))
        assertNull(why)
    }

    /** The report's part (a guard: its shape, one per play by its seq, gone once a play starts). */
    @Test
    fun the_report_says_each_play_that_did_not_start_once_until_one_starts() {
        NotStarted.say("app", "none of its tracks play in this mode", "tr-1")
        val first = NotStarted.json() as JSONObject
        assertEquals(setOf("seq", "reason", "why", "track", "name", "record"), first.keys().asSequence().toSet())
        assertEquals("app", first.getString("reason"))
        assertEquals("tr-1", first.getString("track"))
        NotStarted.say("app", "it has no tracks", null, "Night Walks")
        val second = NotStarted.json() as JSONObject
        assertEquals(first.getInt("seq") + 1, second.getInt("seq"))
        assertEquals(JSONObject.NULL, second.get("track"))
        assertEquals("Night Walks", second.getString("name"))
        NotStarted.clear()
        assertEquals(JSONObject.NULL, NotStarted.json())
    }

    /** PF4: a hold on the first track says so at once; PF7: the player's own error, nothing left to play, too. A skip says nothing. */
    @Test
    fun a_first_tracks_failure_says_why_by_the_services_action() {
        assertEquals("stream-unreached" to "Cratarr did not answer", firstFailed("hold", "ERROR_CODE_IO_NETWORK_CONNECTION_FAILED"))
        assertEquals("player-error" to "ERROR_CODE_DECODING_FAILED", firstFailed("stop", "ERROR_CODE_DECODING_FAILED"))
        assertEquals("stream-refused" to "Cratarr asks to sign in again", firstFailed("wait for sign-in", "ERROR_CODE_IO_BAD_HTTP_STATUS"))
        assertNull(firstFailed("skip", "ERROR_CODE_DECODING_FAILED"))
    }

    /** PF4: the hold's line goes once the play sounds; a play that sounded is no longer one whose failure says "did not start". */
    @Test
    fun a_play_that_sounds_takes_its_line_back_and_is_no_longer_pending() {
        NotStarted.begin()
        assertEquals(true, NotStarted.pending)
        NotStarted.say("stream-unreached", "Cratarr did not answer", "tr-1")
        NotStarted.started()
        assertEquals(JSONObject.NULL, NotStarted.json())
        assertEquals(false, NotStarted.pending)
    }

    /** PF11: PagePlayer's silent returns say why. */
    @Test
    fun a_play_page_player_cannot_hand_on_says_why() {
        val server = Servers.MODE_PREFIX + "s1"
        assertEquals("music on this device is not allowed", refusedPlay(Prefs.MODE_DEVICE, Prefs.MODE_CRATARR, false, true, false))
        assertEquals("its server is no longer set up here", refusedPlay(server, Prefs.MODE_CRATARR, true, false, false))
        assertEquals("it could not switch to the play's mode", refusedPlay(Prefs.MODE_DEVICE, Prefs.MODE_CRATARR, true, true, true))
        assertNull(refusedPlay(Prefs.MODE_DEVICE, Prefs.MODE_CRATARR, true, true, false))
        assertNull(refusedPlay(Prefs.MODE_CRATARR, Prefs.MODE_CRATARR, true, true, true))
        assertNull(refusedPlay(null, Prefs.MODE_CRATARR, false, false, false))
    }

    /** The service never connected: the page still hears it, nothing playing. */
    @Test
    fun with_no_player_the_page_gets_the_part_alone() {
        NotStarted.say("app", "the player did not start", null)
        val m = NotStarted.alone()
        assertEquals("player", m.getString("type"))
        assertEquals(-1, m.getInt("index"))
        assertEquals("the player did not start", m.getJSONObject("notStarted").getString("why"))
        NotStarted.clear()
    }
}
