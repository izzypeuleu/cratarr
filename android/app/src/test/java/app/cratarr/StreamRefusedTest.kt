package app.cratarr

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** A track's file refused: the session only when the refusal is about it (Cratarr's 401, or a proxy's 403 not letting the
 *  device in), so the player waits for the sign-in. Cratarr's own 403 (in its JSON) refuses that one track: the player goes on
 *  past it, as past any track that cannot be had, never holding the whole queue for a sign-in. */
class StreamRefusedTest {
    private fun headers(vararg h: Pair<String, String>) = h.associate { (k, v) -> k to listOf(v) }

    @Test
    fun theSessionRefusedHoldsEveryTrack() {
        assertTrue(streamRefused(401, headers("Content-Type" to "application/json", "WWW-Authenticate" to "Cookie realm=\"Cratarr\"")))
        assertTrue("a proxy's 403", streamRefused(403, headers("Content-Type" to "text/html")))
        assertTrue("a proxy's bare 403", streamRefused(403, headers()))
    }

    @Test
    fun cratarrRefusingOneTrackRefusesThatTrackOnly() {
        assertFalse(streamRefused(403, headers("Content-Type" to "application/json")))
        assertFalse("its header's name as it came", streamRefused(403, headers("content-type" to "application/json; charset=utf-8")))
    }

    @Test
    fun anythingElseIsNoRefusal() {
        for (code in listOf(404, 410, 416, 500, 502)) assertFalse("$code", streamRefused(code, headers("Content-Type" to "text/html")))
    }
}
