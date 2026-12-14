package app.cratarr

import app.cratarr.Plays.NoAccount
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** TYPED-CONTRACT-T1 D17: `/api/me`'s 404s say why by `reason` (`sign_in_off`, `no_one_signed_in`) beside their text;
 *  the app tells them apart by it alone, whatever the text says. */
class NoAccountTest {
    @Test
    fun the_reason_says_which_whatever_the_text() {
        val off = """{"error":"Sign-in is not used here.","reason":"sign_in_off"}"""
        val nobody = """{"error":"Nobody here yet.","reason":"no_one_signed_in"}"""
        assertEquals(NoAccount.SIGN_IN_OFF, Plays.noAccount(404, off))
        assertEquals(NoAccount.NO_ONE_SIGNED_IN, Plays.noAccount(404, nobody))
        assertEquals("one user", "", Plays.accountOf(404, off))
        assertNull(Plays.accountOf(404, nobody))
        assertTrue(Plays.signedOut(404, nobody, null))
        assertFalse(Plays.signedOut(404, off, null))
    }

    @Test
    fun the_reason_wins_over_a_text_that_says_otherwise() {
        assertEquals(NoAccount.NO_ONE_SIGNED_IN, Plays.noAccount(404, """{"error":"Signing in is off: there is one user.","reason":"no_one_signed_in"}"""))
        assertEquals(NoAccount.SIGN_IN_OFF, Plays.noAccount(404, """{"error":"No one is signed in.","reason":"sign_in_off"}"""))
    }

    @Test
    fun no_reason_is_neither_whatever_the_text() {
        // No fallback to the text (the owner's rule: no backwards compatibility; the app and the server land together).
        assertNull(Plays.noAccount(404, """{"error":"Signing in is off: there is one user."}"""))
        assertNull(Plays.noAccount(404, """{"error":"No one is signed in."}"""))
        assertNull(Plays.accountOf(404, """{"error":"Signing in is off: there is one user."}"""))
        assertFalse(Plays.signedOut(404, """{"error":"No one is signed in."}""", null))
    }

    @Test
    fun nothing_else_is_either() {
        assertNull(Plays.noAccount(404, """{"error":"Not found","reason":"something_else"}"""))
        assertNull(Plays.noAccount(404, "not json"))
        assertNull(Plays.noAccount(404, null))
        assertNull(Plays.noAccount(200, """{"name":"ann","reason":"sign_in_off"}"""))
        assertNull(Plays.noAccount(403, null))
    }
}
