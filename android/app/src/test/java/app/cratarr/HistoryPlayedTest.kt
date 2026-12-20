package app.cratarr

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File

/**
 * The queue's history holds only what played (decision 0033, amended; SCENARIOS-HP HP1, HP2), on the app's own doors: a jump a
 * car, the lock screen or a controller asks of the session, and a play from Android with a start. The unit tests have no rules
 * library (D04), so these read the source: the place is the rules' `jumpPlace`, whose cases are the rules crate's (jump_place.json).
 */
class HistoryPlayedTest {
    private fun source(name: String) = File("src/main/java/app/cratarr/$name").readText().replace("\r\n", "\n")

    @Test
    fun a_jump_past_the_next_moves_the_track_there_first_by_the_rules() {
        val service = source("PlayerService.kt")
        val seek = service.substringAfter("override fun seekTo(mediaItemIndex: Int, positionMs: Long)").substringBefore("override fun seekToNext()")
        assertTrue("the place is the rules'", seek.contains("jumpPlace("))
        assertTrue("moved there before it plays", seek.contains("moveMediaItem("))
    }

    @Test
    fun a_play_from_android_with_a_start_leaves_the_tracks_before_it_out() {
        val service = source("PlayerService.kt")
        val set = service.substringAfter("override fun onSetMediaItems(", "")
        assertTrue("the session's play with a start is the app's", set.isNotEmpty())
        assertTrue("from the start on, by the rules (SCENARIOS-PB)", set.substringBefore("\n    }").contains("start.toUInt()"))
        assertFalse("never the items before it", set.substringBefore("\n    }").contains("startIndex, startPositionMs)"))
    }
}
