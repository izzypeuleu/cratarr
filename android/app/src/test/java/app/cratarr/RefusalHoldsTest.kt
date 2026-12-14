package app.cratarr

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** A refusal holds the app's requests to an address back (and asks for a sign-in) only when it is about the session: Cratarr's
 *  401 (no session, or it ended; served/access.rs, with its Cookie challenge), or a proxy in front not letting the device in (a
 *  403 that is not Cratarr's: asking again would get the phone banned as a prober). Cratarr's own 403 (an answer in its JSON:
 *  for administrators, a key that only reads, a wrong password, a shared player away) refuses that one request, never the session. */
class RefusalHoldsTest {
    @Test
    fun cratarrsRefusedSessionHolds() {
        assertTrue(refusalHolds(401, "application/json"))
        assertTrue("a proxy's sign-in", refusalHolds(401, "text/html"))
    }

    @Test
    fun aProxyNotLettingTheDeviceInHolds() {
        assertTrue(refusalHolds(403, "text/html; charset=utf-8"))
        assertTrue(refusalHolds(403, "text/plain"))
        assertTrue("no body", refusalHolds(403, null))
    }

    @Test
    fun cratarrsOwnRefusalOfOneRequestNeverHolds() {
        assertFalse("for administrators", refusalHolds(403, "application/json"))
        assertFalse(refusalHolds(403, "application/json; charset=utf-8"))
        assertFalse(refusalHolds(403, "Application/JSON"))
    }

    @Test
    fun anAnswerNeverHolds() {
        for (code in listOf(200, 204, 304, 404, 409, 410, 429, 500, 502)) assertFalse("$code", refusalHolds(code, "application/json"))
    }
}
