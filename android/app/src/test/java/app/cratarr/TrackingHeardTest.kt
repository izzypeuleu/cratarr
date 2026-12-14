package app.cratarr

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File

/** 0.19.3 (the repository audit, 2026-12-10): tracking switched off on another device stops this device's scrobbles. The app
 *  knew the account's tracking only as its page last told it, so with the page not opened since, its player went on sending
 *  each play to ListenBrainz and Last.fm. Before anything goes out it asks Cratarr's server for the account's tracking
 *  ([Scrobblers]' trackingNow), going by the page's word only where the server does not answer. */
class TrackingHeardTest {
    private val source = File("src/main/java/app/cratarr/Scrobblers.kt").readText().replace("\r\n", "\n")

    /** The function from `head` to its close. */
    private fun body(head: String): String {
        val from = source.indexOf(head)
        assertTrue(head, from >= 0)
        return source.substring(from, source.indexOf("\n    }\n", from))
    }

    @Test
    fun what_waits_and_what_plays_now_go_out_only_once_the_server_says_tracking_is_on() {
        for (head in listOf("fun send(", "fun playing(")) {
            val b = body(head)
            val asks = b.indexOf("trackingNow(")
            assertTrue("$head asks the server's word", asks >= 0)
            val out = listOf("sendHere(", "lbSubmit(", "toServer(").map(b::indexOf).filter { it >= 0 }
            assertTrue("$head sends", out.isNotEmpty())
            assertTrue("$head asks before it sends", out.all { asks < it })
        }
    }

    /** The server's answer read as the page reads it (`tracking !== false`). */
    @Test
    fun the_servers_answer_is_read_as_the_page_reads_it() {
        assertEquals(false, Scrobblers.trackingFrom("""{"version":3,"settings":{"tracking":false}}"""))
        assertEquals(true, Scrobblers.trackingFrom("""{"version":3,"settings":{"tracking":true}}"""))
        assertEquals("never chosen: on", true, Scrobblers.trackingFrom("""{"version":0,"settings":{}}"""))
        assertEquals("no settings kept: on", true, Scrobblers.trackingFrom("""{"version":0,"settings":null}"""))
        assertEquals("no answer", null, Scrobblers.trackingFrom("<html>"))
    }
}
