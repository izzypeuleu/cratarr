package app.cratarr

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File

/**
 * The queue keeps at most 500 played tracks behind the playing one (0.19.6; the 12-10 audit's Android 12; the owner,
 * 2026-12-17, by question: "500"). Repeat all adds a round each time the last track starts and Autoplay a batch when
 * fewer than three are ahead, and nothing took the played ones away: a device left on either for days held thousands,
 * each kept whole in the preferences every 30 s and read whole at each track's start. 500 is the rules crate's
 * QUEUE_MOST, the most one play holds, so repeat all's next round, made from the queue's last one, always finds it whole.
 * Read from the sources (no player here).
 */
class PlayedBehindTest {
    private fun source(name: String) = File("src/main/java/app/cratarr/$name").readText().replace("\r\n", "\n")

    @Test
    fun as_each_track_starts_the_played_ones_past_the_most_go() {
        val events = source("PlayerService.kt").substringAfter("override fun onEvents(", "").substringBefore("\n        }\n")
        assertTrue("the player's events are the service's", events.isNotEmpty())
        val starts = events.substringAfter("Player.EVENT_MEDIA_ITEM_TRANSITION)) {", "").substringBefore("\n            }\n")
        assertTrue("where a track starts and the queue changes", starts.isNotEmpty())
        assertTrue("the played ones past the most go: $starts", starts.contains("dropPlayed(player)"))
    }

    @Test
    fun the_most_kept_behind_is_the_most_one_play_holds() {
        val most = Regex("""const val PLAYED_MOST = (\d+)""").find(source("Tracks.kt"))?.groupValues?.get(1)
        val rules = Regex("""pub const QUEUE_MOST: usize = (\d+);""").find(File("../../server/rules/src/lib.rs").readText())?.groupValues?.get(1)
        assertTrue("the rules crate's QUEUE_MOST", rules != null)
        assertTrue("the app's most behind, $most, is the rules crate's QUEUE_MOST, $rules", most == rules)
    }

    @Test
    fun past_the_most_the_oldest_go_never_the_playing_one_nor_those_ahead() {
        assertEquals("the first track plays", 0, playedOver(0))
        assertEquals("the most behind, all kept", 0, playedOver(PLAYED_MOST))
        assertEquals("one past it: the oldest goes", 1, playedOver(PLAYED_MOST + 1))
        assertEquals("days of repeat all", 2_500, playedOver(3_000))
        assertEquals("nothing plays", 0, playedOver(-1))
    }
}
