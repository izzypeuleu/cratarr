package app.cratarr

import app.cratarr.PlayerCommands.From
import org.junit.Assert.assertEquals
import org.junit.Test

/** SCENARIOS-PLAIN: switching devices bypasses every play effect, on every player (the owner, 2026-10-27; P2 2026-12-05). */
class ToggledTest {
    @Test
    fun a_plain_toggle_from_cratarr_pauses_and_plays_at_once() {
        assertEquals(Toggled.PAUSE_AT_ONCE, toggled(From.PLAY_ON, playing = true, plain = true))
        assertEquals(Toggled.PLAY_AT_ONCE, toggled(From.PLAY_ON, playing = false, plain = true))
    }

    @Test
    fun a_plain_toggle_from_the_page_in_the_app_pauses_and_plays_at_once_too() {
        // P2: the page inside the app joining another player (Don't take over): the app's own player, at once.
        assertEquals(Toggled.PAUSE_AT_ONCE, toggled(From.PAGE, playing = true, plain = true))
        assertEquals(Toggled.PLAY_AT_ONCE, toggled(From.PAGE, playing = false, plain = true))
    }

    @Test
    fun an_ordinary_toggle_is_never_at_once() {
        // P4: the page's button, a key, the media session, Home Assistant's play-pause: Start and stop's way.
        for (from in From.values()) {
            assertEquals(from.name, Toggled.PAUSE, toggled(from, playing = true, plain = false))
            assertEquals(from.name, Toggled.PLAY, toggled(from, playing = false, plain = false))
        }
    }
}
