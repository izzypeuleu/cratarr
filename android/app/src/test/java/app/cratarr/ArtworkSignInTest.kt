package app.cratarr

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File

/** 0.19.3 (the repository audit, 2026-12-10): a Jellyfin or Subsonic track's cover in the media session is a stand-in address
 *  (`cratarr-server-cover://{server}/{cover}`), never the server's own with the kept sign-in in it, as its stream is
 *  ([Servers.SCHEME]): the session's metadata is read by any app that controls media. The player's covers loader turns the
 *  stand-in into the picture, fetched here with the sign-in kept here. */
class ArtworkSignInTest {
    private fun source(name: String) = File("src/main/java/app/cratarr/$name").readText().replace("\r\n", "\n")

    /** The function from `head` to the close at `indent`. */
    private fun body(text: String, head: String, indent: String): String {
        val from = text.indexOf(head)
        assertTrue(head, from >= 0)
        return text.substring(from, text.indexOf("\n$indent}\n", from))
    }

    @Test
    fun a_servers_track_publishes_its_cover_without_the_sign_in() {
        val artwork = body(source("Servers.kt"), "fun located(", "    ").lines().filter { "setArtworkUri" in it }
        assertTrue("located sets the cover", artwork.isNotEmpty())
        for (line in artwork) {
            assertFalse("the server's own address, sign-in and all: $line", "coverUrl(" in line)
            assertTrue("the stand-in: $line", "coverUri(" in line)
        }
        assertTrue("the covers loader reads the stand-in", "Servers.COVER_SCHEME" in body(source("DeviceMusic.kt"), "override fun loadBitmap(", "        "))
    }
}
