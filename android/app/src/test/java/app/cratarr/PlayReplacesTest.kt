package app.cratarr

import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File

/**
 * A Play from Android (a car's, the lock screen's) replaces the queue as every Play does, and as no sheet can show there, the
 * tracks added by hand still to come are kept, each in its place (decision 0033, amended 2026-12-14; SCENARIOS-PB PB.6,
 * PB.10). The unit tests have no rules library (D04), so this reads the source: the order is the rules' `playReplace`, whose
 * cases are the rules crate's (play_replace.json). Add to queue's tracks are in a lane of their own (`last`), so it puts
 * each back where it would go.
 */
class PlayReplacesTest {
    private fun source(name: String) = File("src/main/java/app/cratarr/$name").readText().replace("\r\n", "\n")

    @Test
    fun a_play_from_android_replaces_the_queue_keeping_what_was_added_by_the_rules() {
        val set = source("PlayerService.kt").substringAfter("override fun onSetMediaItems(", "").substringBefore("\n    }")
        assertTrue("the session's play is the app's", set.isNotEmpty())
        assertTrue("the order is the rules'", set.contains("playReplace("))
        assertTrue("what was added by hand is kept: no sheet shows there", set.contains("keep = true"))
        assertTrue("from the queue that plays", set.contains("player.currentMediaItemIndex"))
    }

    @Test
    fun add_to_queue_s_tracks_are_read_in_their_own_lane() {
        val lanes = source("Radio.kt").substringAfter("internal fun laneOf(", "").substringBefore("\n}")
        assertTrue("Play next's", lanes.contains("\"next\" -> QueueLane.NEXT"))
        assertTrue("Add to queue's, as the rules name it", lanes.contains("\"last\" -> QueueLane.LAST"))
    }
}
