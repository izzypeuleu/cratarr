package app.cratarr

import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File

/**
 * SCENARIOS-RD1 RD1.3 and RD1.4, the app's half: a lane's turn for the playing track is asked once; an empty answer keeps its mark
 * (Radio.kt:207 cleared it, so every queue change asked again), is said once (the caller's log line) and stands in the reports'
 * `notice` while that track plays. The answers are a stand-in server's and a stand-in device's: the player and Android are not here.
 */
class RadioNothingTest {
    private val track = "cratarr/tr-1/e1"

    /** A stand-in for Cratarr's answer to `POST /api/radio/next`. */
    private fun cratarr(tracks: Int, why: String?) = Answer.of(
        JSONObject().put("tracks", JSONArray((1..tracks).map { JSONObject().put("id", "tr-$it") })).apply { why?.let { put("why", it) } }.toString(),
        "cratarr",
    )!!

    /** RD1.3 (red first): an empty answer for the playing entry; the queue changes three times while it plays (each asks the lane
     *  again); a Radio setting changes. One ask, said once, a notice while it plays; the setting's change asks once more. */
    @Test
    fun an_empty_radio_answer_is_asked_once_and_reported() {
        val turn = Turn("radio")
        assertTrue("the entry's turn is asked", turn.asks("e1"))
        assertTrue("said, once: the caller logs it", turn.answered("e1", current = true, answer = cratarr(0, "all_queued"), track = track))
        repeat(3) { assertFalse("a queue change asks nothing more for e1", turn.asks("e1")) }
        val notice = turn.notice(track)!!
        assertEquals(listOf("radio", "all_queued", track), listOf(notice.what, notice.why, notice.track))
        assertNull("another track plays: it no longer stands", turn.notice("cratarr/tr-2/e2"))
        turn.forget()
        assertNull("a setting's change takes it off", turn.notice(track))
        assertTrue("and asks once", turn.asks("e1"))
        assertFalse(turn.asks("e1"))
    }

    /** RD1.2's rule for the app: an answer that comes after another track started, or after the lane was switched or changed, says
     *  nothing; its mark goes, as radio-fix has it. An answer with tracks says nothing either. */
    @Test
    fun a_late_answer_or_one_with_tracks_says_nothing() {
        val turn = Turn("radio")
        turn.asks("e1")
        assertFalse("late", turn.answered("e1", current = false, answer = cratarr(0, "none_alike"), track = track))
        assertNull(turn.notice(track))
        assertTrue("its mark went with it", turn.asks("e1"))
        assertFalse("tracks", turn.answered("e1", current = true, answer = cratarr(2, null), track = track))
        assertNull(turn.notice(track))
    }

    /** Autoplay's turn is the playing track, the queue and the Autoplay standing (RD1, Q-RD1-3): the same key asks once; another
     *  queue is another turn. */
    @Test
    fun autoplay_is_not_asked_again_while_the_track_the_queue_and_autoplay_stand() {
        val turn = Turn("autoplay")
        val key = Turn.autoplayKey("e1", listOf("tr-1", "tr-2"), "similar|false|false", false)
        assertTrue(turn.asks(key))
        assertTrue(turn.answered(key, current = true, answer = cratarr(0, "none_alike"), track = track))
        assertFalse(turn.asks(Turn.autoplayKey("e1", listOf("tr-1", "tr-2"), "similar|false|false", false)))
        assertEquals("autoplay", turn.notice(track)!!.what)
        assertTrue("a queue changed", turn.asks(Turn.autoplayKey("e1", listOf("tr-1", "tr-2", "tr-3"), "similar|false|false", false)))
        assertNull("a new turn: the old word no longer stands", turn.notice(track))
    }

    /** The answers read as they come: Cratarr's and the device's rules give the why (data, never worked out here); a source with no
     *  rule (a server's mix, the downloads) says `unknown`; a device with no rules library says `no_rules` (Q-RD1-4). */
    @Test
    fun an_answers_why_is_the_rules_word_or_says_none_is_known() {
        assertEquals("all_queued", cratarr(0, "all_queued").why)
        assertNull("tracks: no why", cratarr(1, null).why)
        assertEquals("unknown", cratarr(0, null).why)
        assertEquals("none_here", Answer.of("{\"tracks\":[],\"why\":\"none_here\"}", "offline")!!.why)
        assertEquals("unknown", Answer.of(JSONArray(), "mix").why)
        assertEquals(listOf("no_rules", "offline"), Answer.noRules().let { listOf(it.why, it.from) })
        assertNull("no answer: none", Answer.of(null as String?, "cratarr"))
    }

    /** RD1.3/RD1.4: the notice goes out in both reports (the app's page's and Play On's), and the one line is the player's, in its
     *  link log, with what it found and where from. Read from the source: the service does not run in a unit test. */
    @Test
    fun the_reports_carry_the_notice_and_the_player_logs_its_line() {
        val src = { f: String -> File("src/main/java/app/cratarr/$f").readText() }
        assertTrue(src("PagePlayer.kt").contains(".put(\"notice\", Said.json("))
        assertTrue(src("PlayOnLink.kt").contains(".put(\"notice\", Said.json("))
        val radio = src("Radio.kt")
        assertTrue(radio.contains("found nothing\""))
        assertTrue(radio.contains("LinkLog.add(app, "))
        assertFalse("no reason worked out here", radio.contains("\"all_queued\"") || radio.contains("\"none_alike\""))
    }

    /** SCENARIOS-S3.1 (red first): a fresh server's "being prepared" is never "nothing found": no why, no notice, no line, and the
     *  turn asked again (its mark gone). */
    @Test
    fun a_preparing_answer_is_not_nothing_found() {
        val a = Answer.of("{\"preparing\":true}", "cratarr")!!
        assertTrue("being prepared", a.preparing)
        assertNull("no why: nothing was found missing", a.why)
        val turn = Turn("radio")
        assertTrue(turn.asks("e1"))
        turn.notYet("e1")
        assertNull("nothing said", turn.notice(track))
        assertTrue("asked again", turn.asks("e1"))
        val radio = File("src/main/java/app/cratarr/Radio.kt").readText()
        assertTrue("Radio asks again on the backoff", radio.contains("Scorer.main.postDelayed({ insert(app, player, server, locate) }, Answer.PREPARING_MS)"))
        assertTrue("Autoplay too", radio.contains("Scorer.main.postDelayed({ fill(app, player, server, locate) }, Answer.PREPARING_MS)"))
    }
}
