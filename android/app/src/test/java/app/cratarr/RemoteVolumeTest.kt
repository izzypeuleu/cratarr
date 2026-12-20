package app.cratarr

import org.junit.Assert.assertEquals
import org.junit.Test

/**
 * The volume keys on a player this device drives (#11): the player's view reports a level about a second after it changed, so
 * each press steps from the level last asked for until a view reports it, and Android's slider counts in the keys' steps.
 */
class RemoteVolumeTest {
    @Test
    fun a_burst_of_presses_before_any_view_steps_each_time() {
        var asked: RemoteVolume.Asked? = null
        val levels = (0 until 17).map { n ->
            asked = RemoteVolume.press(asked, 80, -1, n * 100L)
            asked!!.level to RemoteVolume.shown(asked, 80, n * 100L)
        }
        assertEquals((75 downTo 0 step 5).toList() + 0, levels.map { it.first })
        assertEquals((15 downTo 0).toList() + 0, levels.map { it.second })
    }

    @Test
    fun a_view_arriving_late_leaves_a_newer_level_asked_for_standing() {
        val first = RemoteVolume.press(null, 80, -1, 0)
        val second = RemoteVolume.press(first, 80, -1, 200)
        assertEquals(70, second.level)
        // The first press's level reported after the second was asked for: the second stands, shown and stepped from.
        assertEquals(14, RemoteVolume.shown(second, 75, 900))
        assertEquals(65, RemoteVolume.press(second, 75, -1, 900).level)
        // Once a view reports it, the view's level is the one stepped from.
        assertEquals(14, RemoteVolume.shown(second, 70, 1_500))
        assertEquals(75, RemoteVolume.press(second, 70, 1, 1_500).level)
    }

    @Test
    fun a_level_no_view_reports_gives_way_to_the_view_after_its_hold() {
        val asked = RemoteVolume.press(null, 80, -1, 0)
        assertEquals(15, RemoteVolume.shown(asked, 80, RemoteVolume.HOLD_MS - 1))
        assertEquals(16, RemoteVolume.shown(asked, 80, RemoteVolume.HOLD_MS))
        assertEquals(75, RemoteVolume.press(asked, 80, -1, RemoteVolume.HOLD_MS).level)
    }

    @Test
    fun the_slider_counts_in_the_keys_steps() {
        // Media3 moves the slider one unit while a press is answered: one unit is the press's step.
        assertEquals(20, RemoteVolume.UNITS)
        assertEquals(65, RemoteVolume.level(13))
        assertEquals(100, RemoteVolume.level(25))
        // A level set elsewhere between steps: shown at the nearest, and a press goes to the next.
        assertEquals(14, RemoteVolume.shown(null, 72, 0))
        assertEquals(75, RemoteVolume.press(null, 72, 1, 0).level)
        assertEquals(65, RemoteVolume.press(null, 72, -1, 0).level)
    }
}
