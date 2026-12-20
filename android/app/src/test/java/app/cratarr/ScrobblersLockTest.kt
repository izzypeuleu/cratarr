package app.cratarr

import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File

/** 0.19.6 (the repository audit, 2026-12-10, Android #3): the scrobbler held its lock while it sent. [Scrobblers]' sendHere
 *  and handOver were synchronized on the object, as a play's add and the sign-ins' seal are, and posted to ListenBrainz,
 *  Last.fm and Cratarr inside it, each request up to 10 s to connect and 20 s to read. A play counted then (Plays.heard, on
 *  the player's main thread) waited for them, and the player, its session and the page with it: up to a minute on a slow
 *  network. The lock holds the reads and writes of the queues and the sign-ins only; what goes out goes out with it let go. */
class ScrobblersLockTest {
    private val source = File("src/main/java/app/cratarr/Scrobblers.kt").readText().replace("\r\n", "\n")

    /** The calls that reach the network. */
    private val network = listOf("lbSubmit(", "lfm(", "toServer(", "heard(", "Net.open(", "openConnection(")

    /** The source from the brace at [open] to the one that closes it. */
    private fun block(open: Int): String {
        var depth = 0
        for (i in open until source.length) {
            when (source[i]) {
                '{' -> depth++
                '}' -> if (--depth == 0) return source.substring(open, i + 1)
            }
        }
        return source.substring(open)
    }

    /** What runs with the lock held, by where it is: each synchronized function's body, and each synchronized block. */
    private fun locked(): Map<String, String> {
        val parts = linkedMapOf<String, String>()
        for (m in Regex("""@Synchronized\s+(?:private\s+)?fun (\w+)""").findAll(source)) {
            parts["fun ${m.groupValues[1]}"] = block(source.indexOf('{', m.range.last))
        }
        for (m in Regex("""synchronized\(\w+\)\s*\{""").findAll(source)) {
            parts["the block at line ${source.substring(0, m.range.first).count { it == '\n' } + 1}"] = block(m.range.last)
        }
        return parts
    }

    @Test
    fun nothing_goes_out_while_the_lock_is_held() {
        for ((where, text) in locked()) {
            for (call in network) assertFalse("$where calls $call with the lock held", text.contains(call))
        }
    }

    /** A play counted and the sign-ins sealed keep the lock, so neither write is lost to the other's. */
    @Test
    fun a_play_counted_and_the_sign_ins_sealed_take_the_lock() {
        val parts = locked().keys
        for (f in listOf("fun add", "fun seal")) assertTrue("$f takes the lock", f in parts)
    }

    /** Every write of a queue is made with the lock held: a send's own write, of the queue read again there, keeps a play
     *  counted while the send was out. */
    @Test
    fun every_write_of_a_queue_is_made_with_the_lock_held() {
        val writes = Regex("""putString\((?:QUEUE|HANDOVER|Who\.keyed\(context, store\))""")
        val all = writes.findAll(source).count()
        val held = locked().values.sumOf { writes.findAll(it).count() }
        assertTrue("the queues are written", all > 0)
        assertEquals("every write of a queue is under the lock", all, held)
    }

    private fun ids(plays: JSONArray) = (0 until plays.length()).map { plays.getJSONObject(it).getString("id") }

    /** The queue after a send, from the one stored by then: a play counted while the send was out waits for every service, one
     *  sent to every service goes, and one sent to one service only waits for the other, its id kept as sent to the first. */
    @Test
    fun a_play_counted_while_a_send_was_out_stays_queued() {
        val now = 1_800_000_000L
        fun play(id: String) = JSONObject().put("id", id).put("at", now - 60).put("artist", "Artist").put("title", "Title")
        val stored = JSONObject().put("plays", JSONArray().put(play("both")).put(play("one")).put(play("meanwhile")))
        val sent = JSONObject().put("listenbrainz", JSONArray().put("both").put("one")).put("lastfm", JSONArray().put("both"))
        val after = Scrobblers.afterSend(stored, sent, listOf("listenbrainz", "lastfm"), now)
        assertEquals(listOf("one", "meanwhile"), ids(after.getJSONArray("plays")))
        assertEquals(listOf("one"), after.getJSONObject("sent").getJSONArray("listenbrainz").let { a -> (0 until a.length()).map { a.getString(it) } })
        assertEquals(0, after.getJSONObject("sent").getJSONArray("lastfm").length())
        assertEquals("with no service signed in, every play waits", 3, Scrobblers.afterSend(stored, JSONObject(), emptyList(), now).getJSONArray("plays").length())
    }

    /** The hand-over's queue after a batch went: those handed over leave it by their ids, so a play counted meanwhile
     *  stays. */
    @Test
    fun a_play_counted_while_a_hand_over_was_out_stays_queued() {
        val stored = JSONObject().put("plays", JSONArray().put(JSONObject().put("id", "handed")).put(JSONObject().put("id", "meanwhile")))
        assertEquals(listOf("meanwhile"), ids(Scrobblers.afterHandOver(stored, setOf("handed")).getJSONArray("plays")))
    }
}
