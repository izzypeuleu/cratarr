package app.cratarr

/**
 * The volume keys on a player this device drives ([RemotePlayer]): the level each press asks for, and what Android's volume
 * slider shows (#11). The player's view reports a level about a second after it changed, so a press steps from the level last
 * asked for while it stands, until a view reports it or [HOLD_MS] passes, never from a view older than the ask: a burst of
 * presses steps each time, and a view arriving late leaves a newer level standing. The slider counts in the keys' steps, so
 * Media3's own move of one unit while a press is answered is the press's step, and nothing jumps back after.
 */
internal object RemoteVolume {
    /** A volume key's step on the player driven (of 100). */
    const val STEP = 5

    /** The slider's units: 0 to 100 in steps of [STEP]. */
    const val UNITS = 100 / STEP

    /** How long a level asked for stands with no view reporting it (ms): past the channel's second, then the view's stands. */
    const val HOLD_MS = 3_000L

    /** A level asked for (0 to 100), and when (ms). */
    data class Asked(val level: Int, val at: Long)

    /** What was [asked], while it still stands at [now] beside the view's [level]: until a view reports it, or [HOLD_MS] passes. */
    fun standing(asked: Asked?, level: Int, now: Long): Asked? = asked?.takeIf { it.level != level && now - it.at < HOLD_MS }

    /** A press, [by] 1 up or -1 down, beside the view's [level] and what was [asked]: the level it asks for at [now], a step on. */
    fun press(asked: Asked?, level: Int, by: Int, now: Long): Asked = Asked(level(shown(asked, level, now) + by), now)

    /** The slider's units at [now]: the level asked for while it stands, else the view's [level], at the nearest step. */
    fun shown(asked: Asked?, level: Int, now: Long): Int = ((standing(asked, level, now)?.level ?: level) + STEP / 2) / STEP

    /** The level the slider's [units] ask for. */
    fun level(units: Int): Int = (units * STEP).coerceIn(0, 100)
}
