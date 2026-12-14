package app.cratarr

import org.json.JSONObject
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File

/** The app knows Cratarr by its health check's body as the server sends it today (settings.rs `health`: status, instance, web,
 *  short_of_space, facts; its count of playlists went 2026-11-26), and takes nothing else for Cratarr. */
class HealthIsCratarrTest {
    /** Today's body, field for field as the server builds it. */
    private val today = """{"status":"ok","instance":"0123456789abcdef0123456789abcdef","web":{"version":"0.19.0","build":"1965d81"},"short_of_space":false,"facts":true}"""

    @Test
    fun todaysHealthIsCratarrs() {
        assertTrue(Reach.isCratarr(today))
        assertTrue("before its page is built: no web", Reach.isCratarr("""{"status":"ok","instance":"0123456789abcdef0123456789abcdef","web":null,"short_of_space":false,"facts":false}"""))
    }

    @Test
    fun neverABodyWithoutStatusOkAndAnInstance() {
        assertFalse("no instance", Reach.isCratarr("""{"status":"ok","web":null,"short_of_space":false,"facts":true}"""))
        assertFalse("an instance of none", Reach.isCratarr("""{"status":"ok","instance":null,"short_of_space":false}"""))
        assertFalse("an empty instance", Reach.isCratarr("""{"status":"ok","instance":""}"""))
        assertFalse("another status", Reach.isCratarr("""{"status":"starting","instance":"0123456789abcdef0123456789abcdef"}"""))
        assertFalse("another server's health", Reach.isCratarr("""{"status":"ok"}"""))
        assertFalse("not JSON", Reach.isCratarr("<html>sign in</html>"))
        assertFalse("nothing", Reach.isCratarr(""))
    }

    /** Gap 1 (the owner, 2026-12-08): the health check as the server's own type writes it (shared/answers/health.json, written by
     *  the server's tests), every example Cratarr's here too; a change there the app no longer reads fails here, in the gate. */
    @Test
    fun everyHealthTheServersTypeWritesIsCratarrs() {
        val examples = JSONObject(File("../../shared/answers/health.json").readText()).getJSONArray("examples")
        assertTrue("its examples", examples.length() > 0)
        for (n in 0 until examples.length()) {
            val e = examples.getJSONObject(n)
            assertTrue(e.getString("name"), Reach.isCratarr(e.getJSONObject("body").toString()))
        }
    }
}
