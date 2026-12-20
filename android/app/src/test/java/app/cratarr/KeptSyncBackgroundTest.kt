package app.cratarr

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File

/**
 * The kept items' sync from the background (0.19.6; the 12-10 audit's Android 6). Every few hours KeptWorker runs a pass with no
 * window and no foreground service up. A pass that asks the download service to add, remove or hold a download starts that
 * service with a plain `startService`, which Android refuses from the background from 8.0 on (an IllegalStateException): the
 * pass ended at the first one, its lists unsaved, and only Android's own log heard of it. Read from the sources (no device
 * here): the pass changes the downloads through the app's own download manager, on its thread, and wakes the service where
 * Android allows it; a pass that ends early is written to the link log the page and Cratarr read (decision 0104).
 */
class KeptSyncBackgroundTest {
    private val kept = File("src/main/java/app/cratarr/Kept.kt").readText().replace("\r\n", "\n")

    /** A function's body in Kept.kt: from its head to the brace that closes it, at the head's own indent. */
    private fun body(head: String): String {
        val at = kept.indexOf(head)
        assertTrue("$head in Kept.kt", at >= 0)
        val indent = kept.substring(kept.lastIndexOf('\n', at) + 1, at)
        return kept.substring(at, kept.indexOf("\n$indent}\n", at))
    }

    @Test
    fun a_pass_asks_no_service_start_android_refuses_from_the_background() {
        val starts = Regex("""DownloadService\.send\w+\(""").findAll(kept).map { it.value }.toList()
        assertEquals("each is a plain startService, refused from the background", emptyList<String>(), starts)
    }

    @Test
    fun each_change_is_the_download_managers_own_made_on_its_thread() {
        val change = body("private fun change(")
        assertTrue("the app's own manager", change.contains("Downloads.manager(app)"))
        assertTrue("on the thread it is used from, as the service's are", change.contains("Handler(manager.applicationLooper).post"))
        for (asked in listOf("it.addDownload(", "it.removeDownload(", "it.setStopReason(")) assertTrue(asked, kept.contains("change(app) { $asked"))
    }

    @Test
    fun the_service_is_woken_after_a_change_and_a_refusal_ends_nothing() {
        val wake = body("private fun wakeIfChanged(")
        assertTrue("woken as a change asked of it did", wake.contains("DownloadService.start(app, CratarrDownloadService::class.java)"))
        assertTrue("from the background Android refuses: caught", wake.contains("catch (e: IllegalStateException)"))
        assertTrue("after the pass, its lists saved", body("private fun syncHere(").substringAfter("} finally {").contains("wakeIfChanged(app)"))
    }

    @Test
    fun a_pass_that_ends_early_is_written_to_the_link_log() {
        val pass = body("private fun syncHere(")
        val caught = pass.substringAfter("} catch (e: Exception) {", "").substringBefore("} finally {")
        assertTrue("the pass catches what ends it", caught.isNotEmpty())
        assertTrue("and writes it where the page and Cratarr read: $caught", caught.contains("LinkLog.add("))
    }
}
