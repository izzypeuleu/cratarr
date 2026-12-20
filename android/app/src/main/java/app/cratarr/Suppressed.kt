package app.cratarr

import androidx.annotation.OptIn
import androidx.media3.common.Player
import androidx.media3.common.util.UnstableApi
import androidx.media3.common.util.Util

/**
 * Android holding the player back a while (0.19.7, the owner, 2026-12-18, by question): another app took the sound for a
 * moment (voice input, a call), and ExoPlayer still wants to play (`playWhenReady`) with its playback suppressed. Every
 * control shows it paused, by Media3's own rule, the session's (its notification and lock screen show Play then); one Play
 * plays it again.
 */
object Suppressed {
    /** Playing as every control shows it: Media3's rule, a player held back showing Play ([Util.shouldShowPlayButton]). */
    @OptIn(UnstableApi::class)
    fun playing(p: Player): Boolean = !Util.shouldShowPlayButton(p)

    /**
     * Plays [p] by [play]. Held back by another app's moment of sound while it still wants to play, a pause ([pause]) first:
     * a play alone may change nothing then, and the pause makes the play a new ask for the sound (the owner's two taps, in one).
     */
    fun play(p: Player, pause: () -> Unit, play: () -> Unit) {
        if (p.playWhenReady && p.playbackSuppressionReason == Player.PLAYBACK_SUPPRESSION_REASON_TRANSIENT_AUDIO_FOCUS_LOSS) pause()
        play()
    }
}
