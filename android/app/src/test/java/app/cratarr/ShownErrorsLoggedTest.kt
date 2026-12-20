package app.cratarr

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File

/** 0.19.6 (the repository audit, 2026-12-10, Android #7). Decision 0104: every error a person sees is in the log, and a
 *  refusal shown with no log line is a defect of its own. The app's way to that log is its link log ([LinkLog], which goes on
 *  to Cratarr's Diagnostics), yet errors it shows went to logcat only, or nowhere: a scrobble service marked signed out and
 *  its failed sends, a download that failed or whose copy is gone, a kept item Cratarr could not read, and a Download… that
 *  was not saved. Each is written to the link log where it is set. */
class ShownErrorsLoggedTest {
    private fun source(file: String) = File("src/main/java/app/cratarr/$file").readText().replace("\r\n", "\n")

    /** A warning written to the link log. */
    private val warns = Regex("""LinkLog\.add\(\w+, "warn"""")

    /** The function in [text] from [head] to the brace that closes its body. */
    private fun body(text: String, head: String): String {
        val from = text.indexOf(head)
        assertTrue("$head is there", from >= 0)
        var depth = 0
        for (i in text.indexOf('{', from) until text.length) {
            when (text[i]) {
                '{' -> depth++
                '}' -> if (--depth == 0) return text.substring(from, i + 1)
            }
        }
        return text.substring(from)
    }

    /** A sign-in a service refused as signed out shows as broken, with why. */
    @Test
    fun a_scrobble_service_marked_signed_out_is_written_to_the_log() {
        val b = body(source("Scrobblers.kt"), "private fun broken(")
        assertTrue(b.contains("""put("broken", """))
        assertTrue("broken writes a warning", warns.containsMatchIn(b))
    }

    /** A send to a service that fails otherwise leaves its plays waiting, counted on the page: each failure is told. */
    @Test
    fun a_send_to_a_scrobble_service_that_fails_is_written_to_the_log() {
        val s = source("Scrobblers.kt")
        assertTrue("sendHere tells its failures", body(s, "private fun sendHere(").contains("failing(context, s, "))
        assertTrue("failing writes a warning", warns.containsMatchIn(body(s, "private fun failing(")))
    }

    /** A download that fails, heard where the downloads are managed, so with the app's window closed too. */
    @Test
    fun a_failed_download_is_written_to_the_log() {
        val d = source("Downloads.kt")
        assertTrue("the manager is given a listener as it is made", body(d, "fun manager(").contains("addListener("))
        val heard = body(d, "override fun onDownloadChanged(")
        assertTrue(heard.contains("Download.STATE_FAILED"))
        assertTrue("a failed download writes a warning", warns.containsMatchIn(heard))
    }

    /** A finished download whose copy is gone from the store shows as failed (DownloadStateTest): written as the list finds
     *  it. */
    @Test
    fun a_download_whose_copy_is_gone_is_written_to_the_log() {
        assertTrue("the list writes a warning", warns.containsMatchIn(body(source("Downloads.kt"), "fun list(")))
    }

    /** A kept item Cratarr could not read shows its error. */
    @Test
    fun a_kept_item_cratarr_could_not_read_is_written_to_the_log() {
        val b = body(source("Kept.kt"), "private fun ask(")
        assertTrue(b.contains("item.error = "))
        assertTrue("ask writes a warning", warns.containsMatchIn(b))
    }

    /** A Download… not saved shows as failed, on the page and in a notification. */
    @Test
    fun a_download_not_saved_is_written_to_the_log() {
        val b = body(source("ExportSave.kt"), "private fun save(")
        assertTrue(b.contains("""message(job.token, "failed")"""))
        assertTrue("save writes a warning", warns.containsMatchIn(b))
    }

    /** No secret in a line: an address in a download's failure is cut at its query, where another server's stream carries its
     *  sign-in, and before a sign-in in its host part. */
    @Test
    fun an_address_in_a_failure_is_written_without_its_sign_in() {
        assertEquals("Unable to connect to http://music.example/rest/stream?…", withoutQuery("Unable to connect to http://music.example/rest/stream?u=me&t=0123abcd&s=salt"))
        assertEquals("http://music.example/a", withoutQuery("http://me:secret@music.example/a"))
        assertEquals("Response code: 404", withoutQuery("Response code: 404"))
    }
}
