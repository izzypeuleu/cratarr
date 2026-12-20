package app.cratarr

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File

/**
 * Stay ready's notification quieted (the owner, 2026-12-14, by question): its channel the least a channel can be
 * (IMPORTANCE_MIN, folded at the foot of the shade) and no dot on the app's icon. Android keeps a channel's badge as it was made,
 * and its importance as the user left it, so the channel has a new id and the one before 0.19.6, "ready", is deleted at the app's
 * start. Read from the sources (no device here): where the channel is made, with what, and who makes it. Red first at a2642619d.
 */
class StayReadyChannelTest {
    private fun source(name: String) = File("src/main/java/app/cratarr/$name").readText().replace("\r\n", "\n")

    private val ready = source("Ready.kt")
    private val service = source("PlayerService.kt")
    private val main = source("MainActivity.kt")

    /** A `const val`'s string in Ready.kt. */
    private fun named(name: String) = Regex("""const val $name = "([^"]*)"""").find(ready)?.groupValues?.get(1)

    @Test
    fun the_channel_is_made_at_the_least_importance_with_no_badge() {
        val made = Regex("""NotificationChannel\(CHANNEL, [^\n]*?NotificationManager\.(IMPORTANCE_\w+)\)(\.apply \{ setShowBadge\((\w+)\) \})?""").findAll(ready).toList()
        assertEquals("Ready.kt makes its channel in one place", 1, made.size)
        val (importance, _, badge) = made[0].destructured
        assertEquals("the least a notification can be: folded at the foot of the shade", "IMPORTANCE_MIN", importance)
        assertEquals("no dot on the app's icon, set before the channel is made", "false", badge)
    }

    @Test
    fun the_channel_has_a_new_id_and_the_old_one_is_deleted_at_start() {
        assertEquals("the channel before 0.19.6", "ready", named("OLD_CHANNEL"))
        val id = named("CHANNEL")
        assertTrue("the channel has an id", !id.isNullOrEmpty())
        assertNotEquals("a new id: Android keeps the old channel's badge and importance", "ready", id)
        assertTrue("the old one deleted", Regex("""deleteNotificationChannel\(OLD_CHANNEL\)""").containsMatchIn(ready))
        assertTrue("refused while a foreground service's notification is on it, never a crash", ready.contains("catch (e: SecurityException)"))
        val onCreate = main.substringAfter("override fun onCreate(").substringBefore("\n    }\n")
        assertTrue("at the app's start", onCreate.contains("Ready.forgetOld(this)"))
    }

    @Test
    fun the_players_service_uses_the_same_channel() {
        assertFalse("no channel of its own for Ready", service.contains("NotificationChannel(READY_CHANNEL"))
        assertFalse("no id of its own", service.contains("READY_CHANNEL = \"ready\""))
        assertTrue("Ready's channel", service.contains("Ready.channel(this)"))
    }
}
