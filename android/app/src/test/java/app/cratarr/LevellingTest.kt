package app.cratarr

import app.cratarr.rules.Level
import app.cratarr.rules.LevelNeighbour
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File

/**
 * The rule's answers from the players' one table (shared/rules.json's `level`, SCENARIOS-TP18's hand tables): only the rows'
 * own inputs are answered, so no copy of the rule is kept here. A question the table does not hold fails the test.
 */
object LevelTable : Levelling.Rules {
    private val table = JSONObject(File("../../shared/rules.json").readText()).getJSONObject("level")

    private fun JSONObject.num(key: String): Double? = if (isNull(key)) null else getDouble(key)
    private fun JSONObject.text(key: String): String? = if (isNull(key)) null else getString(key)
    private fun rows(name: String): List<JSONObject> = table.getJSONArray(name).let { a -> (0 until a.length()).map(a::getJSONObject) }

    val levelRows get() = rows("level")

    override fun level(trackDown: Double?, albumDown: Double?, albumWise: Boolean, typical: Boolean): Level {
        val r = rows("level").firstOrNull {
            it.num("track") == trackDown && it.num("album") == albumDown && it.getBoolean("album_wise") == albumWise &&
                (it.getString("unknown") == "typical") == typical
        } ?: throw AssertionError("no level row for track $trackDown, album $albumDown, in order $albumWise, typical $typical")
        return Level(r.getDouble("factor"), r.getDouble("shown_db"), r.getBoolean("known"))
    }

    override fun albumWise(album: String?, prev: LevelNeighbour?, next: LevelNeighbour?, shuffled: Boolean): Boolean {
        fun nb(o: Any?) = (o as? JSONObject)?.let { LevelNeighbour(it.text("album"), it.getBoolean("lane")) }
        val r = rows("album_wise").firstOrNull {
            it.text("album") == album && nb(it.opt("prev")) == prev && nb(it.opt("next")) == next && it.getBoolean("shuffled") == shuffled
        } ?: throw AssertionError("no album_wise row for $album, $prev, $next, shuffled $shuffled")
        return r.getBoolean("in_order")
    }

    override fun switchMs() = table.getLong("switch_ms")
}

/** SCENARIOS-TP18's app half: the level decided at a track's start and held (LV1), the server's answer read as the rule
 *  takes it (LV2, L9), a failed ask asked again (LV5). */
class LevellingTest {
    private val decider = Levelling.Decider(LevelTable)

    /** LV1 (red first): an album plays in order; the queue around the playing track changes so it is no longer in order (a
     *  neighbour taken out, TIMELINE_CHANGED with no new start): the level holds to the track's end. */
    @Test
    fun a_level_holds_to_the_tracks_end_when_the_queue_changes() {
        assertTrue("decided at its start", decider.decides("s/3", albumWise = true, typical = true, started = true))
        assertFalse("its neighbours taken out mid-track", decider.decides("s/3", albumWise = false, typical = true, started = false))
        assertFalse("and put back", decider.decides("s/3", albumWise = true, typical = true, started = false))
        assertTrue("the answer that comes late is still this track's", decider.still("s/3", typical = true))
    }

    /** The next start decides anew; so does the same track started again (repeat), another track with no start event (a queue
     *  replaced), and the device's choice for unknown tracks changing (the setting, which glides). */
    @Test
    fun a_start_or_the_setting_decides_anew() {
        decider.decides("s/3", albumWise = true, typical = true, started = true)
        assertTrue("the next track", decider.decides("s/4", albumWise = false, typical = true, started = true))
        assertTrue("the same again", decider.decides("s/4", albumWise = false, typical = true, started = true))
        assertTrue("another track, no start event", decider.decides("s/9", albumWise = false, typical = true, started = false))
        assertTrue("unknown tracks left as they are", decider.decides("s/9", albumWise = false, typical = false, started = false))
        assertFalse("an answer asked under the old choice does not apply", decider.still("s/9", typical = true))
        decider.forget()
        assertTrue("levelling on again", decider.decides("s/9", albumWise = false, typical = false, started = false))
    }

    /** LV2 and L1–L11: the server's answer (`trackDown`/`albumDown`) goes to the rule as it is, a JSON null or a missing key as
     *  not known (a failed ask's `{}`: L9); the factor and the shown dB (1 decimal) are the rule's, never worked out here. */
    @Test
    fun the_answer_goes_to_the_rule_as_it_is() {
        for (r in LevelTable.levelRows) {
            val row = r.getString("row")
            val answer = JSONObject().put("trackDown", r.opt("track")).put("albumDown", r.opt("album"))
            val l = decider.level(answer, r.getBoolean("album_wise"), r.getString("unknown") == "typical")
            assertEquals(row, r.getDouble("factor"), l.factor, 0.0)
            assertEquals(row, r.getDouble("shown_db"), l.shownDb, 0.0)
            assertEquals(row, r.getBoolean("known"), l.known)
        }
        val failed = decider.level(JSONObject(), albumWise = true, typical = true)
        assertEquals("L9: a failed ask is a track not measured", -6.0, failed.shownDb, 0.0)
        assertFalse(failed.known)
        val shown = decider.level(JSONObject().put("trackDown", -3.27).put("albumDown", -5.0), albumWise = false, typical = true)
        assertEquals("LV2: one track, one number (1 decimal)", -3.3, shown.shownDb, 0.0)
    }

    /** LV5: a failed ask is never kept, so the track is asked again at its next start; an answer is kept, the latest by use. */
    @Test
    fun a_failed_ask_is_asked_again() {
        val gains = Levelling.Gains(most = 2)
        gains.answered("s/1", null)
        assertNull("failed: nothing kept", gains["s/1"])
        val g = JSONObject().put("trackDown", -3.27)
        gains.answered("s/1", g)
        assertSame(g, gains["s/1"])
        gains.answered("s/2", JSONObject())
        gains["s/1"]
        gains.answered("s/3", JSONObject())
        assertNull("the one used least long ago goes", gains["s/2"])
        assertSame(g, gains["s/1"])
    }
}
