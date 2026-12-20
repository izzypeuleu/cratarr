package app.cratarr

/**
 * Whether a play this device's player counted goes to the listening services (0.19.9 item 17; server/rules' `scrobble`): a track
 * over 30 s, heard for half its length or 4 minutes, whichever comes first. The player counts more (decision 0022), and Cratarr's
 * history keeps every play; only the scrobble has a floor. One table for the device, the page and the server
 * (server/rules/tests/vectors/scrobbles.json).
 */
object ScrobbleFloor {
    /** Whether a counted play scrobbles: `heardMs` and `lengthMs` as the player knows them, null where it does not. The shared
     *  crate's answer where its library loaded ([RustRules]), else [kotlinScrobbles]. */
    fun scrobbles(heardMs: Long?, lengthMs: Long?): Boolean =
        if (RustRules.on) app.cratarr.rules.scrobbles(heardMs?.div(1000.0), lengthMs?.div(1000.0)) else kotlinScrobbles(heardMs, lengthMs)

    /** [scrobbles] as this app's own Kotlin, for the unit tests and a device where the library did not load. Heard not known:
     *  it does. Length not known: heard 30 s at least. */
    fun kotlinScrobbles(heardMs: Long?, lengthMs: Long?): Boolean {
        val heard = (heardMs ?: return true) / 1000.0
        val length = lengthMs?.div(1000.0) ?: return heard >= SHORTEST_S
        return length > SHORTEST_S && heard >= minOf(length / 2.0, ENOUGH_S)
    }

    /** The shortest track that scrobbles, and the most a long one must be heard (s), as server/rules' `scrobble`. */
    private const val SHORTEST_S = 30.0
    private const val ENOUGH_S = 240.0
}
