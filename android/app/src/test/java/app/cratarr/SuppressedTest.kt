package app.cratarr

import androidx.media3.common.Player
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File
import java.lang.reflect.Proxy

/**
 * Android holding the player back a while (0.19.7, the owner, 2026-12-18, by question): voice input in another app took the
 * sound, and ExoPlayer still wanted to play (`playWhenReady`), its playback suppressed. The page showed it playing, and its
 * Play needed a pause first. While suppressed every control shows it paused, by Media3's own rule (the session's); one Play
 * plays it again, a pause first where it still wants to play, so that play asks Android for the sound again.
 */
class SuppressedTest {
    private fun source(name: String) = File("src/main/java/app/cratarr/$name").readText().replace("\r\n", "\n")

    /** A player answering only what [Suppressed.play] reads. */
    private fun player(wants: Boolean, reason: Int): Player =
        Proxy.newProxyInstance(Player::class.java.classLoader, arrayOf(Player::class.java)) { _, m, _ ->
            when (m.name) {
                "getPlayWhenReady" -> wants
                "getPlaybackSuppressionReason" -> reason
                else -> null
            }
        } as Player

    private fun played(wants: Boolean, reason: Int): List<String> {
        val did = mutableListOf<String>()
        Suppressed.play(player(wants, reason), pause = { did += "pause" }, play = { did += "play" })
        return did
    }

    @Test
    fun one_play_while_held_back_pauses_first_so_it_asks_for_the_sound_again() {
        assertEquals(listOf("pause", "play"), played(true, Player.PLAYBACK_SUPPRESSION_REASON_TRANSIENT_AUDIO_FOCUS_LOSS))
    }

    @Test
    fun any_other_play_is_a_play_alone() {
        assertEquals("paused", listOf("play"), played(false, Player.PLAYBACK_SUPPRESSION_REASON_NONE))
        assertEquals("paused while held back", listOf("play"), played(false, Player.PLAYBACK_SUPPRESSION_REASON_TRANSIENT_AUDIO_FOCUS_LOSS))
        assertEquals("playing", listOf("play"), played(true, Player.PLAYBACK_SUPPRESSION_REASON_NONE))
        val noOutput = played(true, Player.PLAYBACK_SUPPRESSION_REASON_UNSUITABLE_AUDIO_OUTPUT)
        assertEquals("no output to play on: no ask", listOf("play"), noOutput)
    }

    /** A Player runs in no unit test: what every control shows is held to the source, Media3's one rule. */
    @Test
    fun every_control_shows_a_held_back_player_paused_by_media3s_rule() {
        assertTrue(source("Suppressed.kt").contains("fun playing(p: Player): Boolean = !Util.shouldShowPlayButton(p)"))
        val link = source("PlayOnLink.kt")
        assertEquals(2, Regex("""\.put\("playing", service\.startStop\.committed \?: Suppressed\.playing\(p\)\)""").findAll(link).count())
        assertTrue("the page is told when it is held back", link.contains("Player.EVENT_PLAYBACK_SUPPRESSION_REASON_CHANGED,"))
        val toggle = "when (toggled(from, Suppressed.playing(q), m.optBoolean(\"plain\"))) {"
        assertTrue("the page's toggle", source("PlayerCommands.kt").contains(toggle))
    }

    @Test
    fun every_play_asks_again_where_it_is_held_back() {
        val service = source("PlayerService.kt")
        val session = "override fun play() = startStop.play { Suppressed.play(this, pause = { super.pause() }, play = { super.play() }) }"
        assertTrue("the session's: the page's, the notification's, the lock screen's", service.contains(session))
        val commands = source("PlayerCommands.kt")
        val wound = "startStop.play { Suppressed.play(p, pause = p::pause, play = p::play) }"
        assertTrue("Play On's and the device's", commands.contains(wound))
        val plain = "startStop.reset()\n            Suppressed.play(p, pause = p::pause, play = p::play)"
        assertTrue("a plain start", commands.contains(plain))
        assertEquals("Play On's new play too: no play alone left", 0, Regex("""\bp\.play\(\)""").findAll(commands).count())
    }
}
