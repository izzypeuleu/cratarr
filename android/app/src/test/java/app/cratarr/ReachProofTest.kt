package app.cratarr

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File

/** 0.19.3 (the owner, 2026-12-10): the home address, plain http on whatever network the phone is on, is trusted with the
 *  session only when it signs a fresh challenge with the key the app learned at the public address (Cratarr's
 *  `/api/home/key`, `/api/health/proof`), never by the install's id, which the open health check shows anyone: a host at the
 *  same private address on another network could repeat it. Until then nothing of the session goes there, the health check
 *  asked of it included. */
class ReachProofTest {
    private val source = File("src/main/java/app/cratarr/Reach.kt").readText().replace("\r\n", "\n")

    @Test
    fun the_home_address_is_trusted_only_once_it_signs_a_fresh_challenge() {
        assertTrue("the key learned at the public address", "learnHomeKey(context, h)" in source)
        assertTrue("only from Cratarr's own answer there", "if (!h.cratarr || h.code != 200) return\n" in source)
        val own = source.lines().map(String::trim).firstOrNull { it.startsWith("val own = ") }
        assertTrue("trusted only with the proof: $own", own == "val own = provenOwn(context, prefs, l.get(), local)")
        assertTrue("the proof is part of it", "ownCratarr(prefs, h) && provesHome(context, local)" in source)
        assertTrue("its health asked without the session", "kept(context, local, LOCAL_MS, session = false)" in source)
        assertTrue("the health check can go without it", "Net.open(context, \"\$base/api/health\", anyway, session)" in source)
    }

    /** The proof is Cratarr's (`access::home_proof`, held to the same vector there): HMAC-SHA256 under the key's text. */
    @Test
    fun the_proof_is_checked_as_cratarr_makes_it() {
        val fox = "The quick brown fox jumps over the lazy dog"
        assertEquals("f7bc83f430538424b13298e6aa6fb143ef4d59a14946175997479dbc2d1a3cd8", Reach.homeProof("key", fox))
        assertTrue(Reach.proves("key", fox, "f7bc83f430538424b13298e6aa6fb143ef4d59a14946175997479dbc2d1a3cd8"))
        assertTrue("in capitals too", Reach.proves("key", fox, "F7BC83F430538424B13298E6AA6FB143EF4D59A14946175997479DBC2D1A3CD8"))
        assertFalse("another key's", Reach.proves("other", fox, Reach.homeProof("key", fox)))
        assertFalse("another challenge's", Reach.proves("key", "$fox.", Reach.homeProof("key", fox)))
        assertFalse("none", Reach.proves("key", fox, ""))
    }
}
