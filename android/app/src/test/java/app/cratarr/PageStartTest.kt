package app.cratarr

import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File

/**
 * A play from the page starts at the track tapped (0.19.6; the 12-10 audit's Android 11). The page's `index` is a place in
 * its own list; the app plays only the tracks of its mode ([playable]) that it can name ([mediaItems]). Handed on as it
 * came, the index started a list missing an earlier track one track late, and one at or past the end of what plays made
 * the player throw on the main thread, ending the app. The place is [pageStart]'s, and the source sets the queue at it (no
 * player here).
 */
class PageStartTest {
    private val commands = File("src/main/java/app/cratarr/PlayerCommands.kt").readText().replace("\r\n", "\n")

    @Test
    fun a_play_from_the_page_starts_at_a_place_in_what_plays_not_the_pages() {
        val play = commands.substringAfter("private fun playFromPage(", "").substringBefore("\n    }\n")
        assertTrue("the page's play is the app's", play.isNotEmpty())
        val set = play.substringAfter("p.setMediaItems(", "").substringBefore("\n")
        assertTrue("its queue is set", set.isNotEmpty())
        assertFalse("the page's index, a place in the page's list, handed on as it came: $set", set.contains("m.optInt(\"index\""))
        assertTrue("at the place pageStart finds: $set", set.contains("start, position)") && play.contains("= pageStart(m.optJSONArray(\"tracks\")"))
    }

    private fun track(source: String, id: String): JSONObject = JSONObject().put("source", source).put("id", id)

    private fun page(vararg tracks: JSONObject) = JSONArray().apply { tracks.forEach { put(it) } }

    private val here = track(DeviceMusic.SOURCE, "7")

    @Test
    fun the_tapped_track_starts_at_its_place_among_those_that_play_at_the_pages_position() {
        val list = page(here, track("cratarr", "tr-1"), track("cratarr", "tr-2"))
        assertEquals("one of another mode before it: a place earlier", 1 to 42_000L, pageStart(list, 2, 42_000, Prefs.MODE_CRATARR))
        assertEquals("none dropped: as the page said", 1 to 5L, pageStart(page(track("cratarr", "a"), track("cratarr", "b")), 1, 5, Prefs.MODE_CRATARR))
    }

    @Test
    fun one_the_app_cannot_name_counts_as_dropped() {
        val list = page(track("cratarr", ""), JSONObject().put("id", "x"), track("cratarr", "tr-3"))
        assertEquals(0 to 9L, pageStart(list, 2, 9, Prefs.MODE_CRATARR))
    }

    @Test
    fun a_tapped_track_dropped_starts_the_next_that_plays_from_its_start() {
        val list = page(track("cratarr", "tr-1"), here, track("cratarr", "tr-2"))
        assertEquals(1 to 0L, pageStart(list, 1, 42_000, Prefs.MODE_CRATARR))
    }

    @Test
    fun none_after_it_or_a_place_past_the_end_starts_the_last_never_past_it() {
        val list = page(track("cratarr", "tr-1"), track("cratarr", "tr-2"), here)
        assertEquals("the tapped one dropped, the last of the list", 1 to 0L, pageStart(list, 2, 42_000, Prefs.MODE_CRATARR))
        assertEquals("past the page's own end", 1 to 0L, pageStart(list, 9, 42_000, Prefs.MODE_CRATARR))
        assertEquals("before its start", 0 to 0L, pageStart(list, -1, 42_000, Prefs.MODE_CRATARR))
        assertEquals("nothing plays: the first, no seek past it", 0 to 0L, pageStart(page(here), 0, 42_000, Prefs.MODE_CRATARR))
    }
}
