package app.cratarr

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File

/**
 * The queue's past only grows (SCENARIOS-PB PB.11, PB.14; the owner, 2026-12-18): a played track tapped, from a row's Play
 * now or the queue (a car's, the lock screen's, a controller's, the page's), plays again as a new entry right after the
 * playing one; one still to come is moved to; Back steps back ("Back steps back", the owner, 2026-12-18). The unit tests
 * have no rules library (D04), so these read the source: the places are the rules' (`jumpPlace`, `playQueued`), whose cases
 * are the rules crate's.
 */
class PastGrowsTest {
    private fun source(name: String) = File("src/main/java/app/cratarr/$name").readText().replace("\r\n", "\n")

    private fun between(text: String, from: String, to: String) = text.substringAfter(from, "").substringBefore(to)

    @Test
    fun a_jump_to_a_played_entry_plays_it_again_as_a_new_entry() {
        val service = source("PlayerService.kt")
        val seek = between(service, "override fun seekTo(mediaItemIndex: Int, positionMs: Long)", "override fun seekToNext()")
        assertTrue("the place is the rules'", seek.contains("jumpPlace(playingPlace("))
        assertTrue("no place: a new entry, as the rules arrange it", seek.contains("?: return again("))
    }

    @Test
    fun a_new_entry_is_arranged_by_the_rules_and_is_the_queues_own() {
        val service = source("PlayerService.kt")
        val again = between(service, "private fun again(", "\n    }")
        assertTrue("the rules' order", again.contains("playQueued(") && again.contains("arrange("))
        assertTrue("the track again, a new entry", again.contains("againAsNew("))
        val tracks = source("Tracks.kt")
        val fresh = between(tracks, "fun againAsNew(", "\n}")
        assertTrue("a new entry", fresh.contains("UUID.randomUUID()"))
        assertTrue("the queue's own, not added by hand (PB.8)", fresh.contains("remove(\"lane\")"))
    }

    @Test
    fun a_queue_that_ended_counts_its_last_track_as_played() {
        val place = between(source("Queued.kt"), "internal fun playingPlace(", "\n}")
        assertTrue(place.contains("Player.STATE_ENDED -> p.mediaItemCount"))
    }

    @Test
    fun a_rows_play_now_of_a_queued_track_moves_the_queue_to_it() {
        val commands = source("PlayerCommands.kt")
        val add = between(commands, "\"add\" ->", "\"move\" ->")
        assertTrue("the page's asks the rules first", add.substringBefore("} else {").contains("moveToQueued(items"))
        assertFalse("Cratarr's is Play On's, decided there by entry", add.substringAfter("} else {").contains("moveToQueued("))
        val moved = between(commands, "private fun moveToQueued(", "\n    }")
        assertTrue("matched by source and id together (PB.11g)", moved.contains("mediaId == item.mediaId"))
        assertTrue("the rules' order", moved.contains("playQueued(") && moved.contains("arrange("))
    }

    @Test
    fun back_steps_back_as_before() {
        val service = source("PlayerService.kt")
        val previous = between(service, "override fun seekToPrevious()", "override fun setShuffleModeEnabled(")
        assertTrue(previous.contains("Repeat.previous(this@PlayerService, player)) super.seekToPrevious()"))
        assertTrue(service.contains("override fun seekToPreviousMediaItem() = startStop.skip { super.seekToPreviousMediaItem() }"))
        assertFalse("no new entry on Back", previous.contains("again(") || previous.contains("playQueued("))
        assertFalse("Repeat all's wrap as before", source("Repeat.kt").contains("playQueued("))
    }
}
