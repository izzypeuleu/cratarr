package app.cratarr

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File

/**
 * Stay ready after a restart (0.19.6; the owner, 2026-12-16, by question: "Own connected-device service"). From Android 15
 * on the boot broadcast may not start a foreground service of the types in [notAtBoot]; Stay ready's was mediaPlayback, so a
 * ready device that restarted (a power cut) stayed away from Cratarr until someone opened the app. Its service is of a type
 * the boot broadcast may start, its link to Cratarr, with what Android asks for that type; the player's stays mediaPlayback.
 * A start Android still refuses is written down and, where the device stays ready, leaves a "Tap to stay ready"
 * notification that opens the app. Read from the sources and the manifest (no device here).
 */
class ReadyAfterRestartTest {
    private val manifest = File("src/main/AndroidManifest.xml").readText().replace("\r\n", "\n")
    private val strings = File("src/main/res/values/strings.xml").readText()
    private val ready = File("src/main/java/app/cratarr/Ready.kt").readText().replace("\r\n", "\n")

    /** Android 15's list (behavior-changes-15): the types a BOOT_COMPLETED receiver may not start. */
    private val notAtBoot = setOf("dataSync", "camera", "mediaPlayback", "phoneCall", "mediaProjection", "microphone")

    /** A service's foreground types in the manifest. */
    private fun typesOf(service: String): List<String> {
        val entry = Regex("""<service\s+android:name="\.$service"[^>]*?android:foregroundServiceType="([^"]+)"""").find(manifest)
        assertTrue("$service in the manifest, with its type", entry != null)
        return entry!!.groupValues[1].split('|')
    }

    /** A function's body in Ready.kt: from its head to the brace that closes it, at the head's own indent. */
    private fun body(head: String): String {
        val at = ready.indexOf(head)
        assertTrue("$head in Ready.kt", at >= 0)
        val indent = ready.substring(ready.lastIndexOf('\n', at) + 1, at)
        return ready.substring(at, ready.indexOf("\n$indent}\n", at))
    }

    @Test
    fun stay_readys_service_has_a_type_the_boot_broadcast_may_start() {
        val types = typesOf("ReadyService")
        assertTrue("none that Android 15 refuses at boot: $types", types.none { it in notAtBoot })
        assertEquals("its link to Cratarr: a network connection to another device", listOf("connectedDevice"), types)
    }

    @Test
    fun the_type_has_what_android_asks_for_it_both_granted_at_install() {
        for (permission in listOf("FOREGROUND_SERVICE_CONNECTED_DEVICE", "CHANGE_NETWORK_STATE")) {
            assertTrue(permission, manifest.contains("""<uses-permission android:name="android.permission.$permission" />"""))
        }
    }

    @Test
    fun the_service_asks_android_for_the_type_its_manifest_gives() {
        val named = typesOf("ReadyService").joinToString(" or ") {
            "ServiceInfo.FOREGROUND_SERVICE_TYPE_" + Regex("([a-z])([A-Z])").replace(it, "\$1_\$2").uppercase()
        }
        val asked = Regex("""startForeground\(Ready\.NOTIFICATION, Ready\.notification\(this\), ([^)]+)\)""").findAll(ready).map { it.groupValues[1] }.toList()
        assertEquals("one start, of the manifest's type (another, and Android throws)", listOf(named), asked)
    }

    @Test
    fun the_players_service_stays_media_playback() {
        assertEquals(listOf("mediaPlayback"), typesOf("PlayerService"))
    }

    @Test
    fun a_refusal_of_either_kind_is_caught_where_a_start_is_asked() {
        // Android refuses a start from the background (ForegroundServiceStartNotAllowedException, an IllegalStateException)
        // and a type whose permissions are missing (a SecurityException): neither may end the app at boot.
        for (head in listOf("override fun onStartCommand(", "fun ensure(")) {
            val b = body(head)
            for (kind in listOf("IllegalStateException", "SecurityException")) assertTrue("$head catches $kind", b.contains("catch (e: $kind)"))
        }
    }

    @Test
    fun a_refused_start_is_written_down_and_where_it_stays_ready_asks_for_a_tap() {
        val went = body("fun went(")
        assertTrue("the log's line, as before", went.contains("\"cannot stay ready\""))
        assertTrue("where the device stays ready, the notification", went.contains("if (Prefs(context).stayReady) askToTap(context)"))
        val ask = body("private fun askToTap(")
        assertTrue("its words", ask.contains("R.string.tap_to_stay_ready"))
        assertTrue("its words' text", strings.contains("""<string name="tap_to_stay_ready">Tap to stay ready</string>"""))
        assertTrue("a channel of its own, shown as Tap to play's is", Regex("""NotificationChannel\(TAP_CHANNEL, [^\n]*IMPORTANCE_LOW\)""").containsMatchIn(ask))
        assertTrue("a tap opens the app, which starts Stay ready from the front", ask.contains(".setContentIntent(open(context))"))
        assertTrue("the app's own page", body("private fun open(").contains("MainActivity::class.java"))
        assertTrue("gone once tapped", ask.contains(".setAutoCancel(true)"))
    }

    @Test
    fun ready_again_or_not_staying_ready_the_notification_goes() {
        val went = body("fun went(")
        assertTrue("ready again, whichever start of the app posted it", went.indexOf("untap(context)") in 0 until went.indexOf("if (now == failing) return"))
        assertTrue("Stay ready turned off", body("fun ensure(").substringBefore("return\n").contains("untap(app)"))
    }
}
