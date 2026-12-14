package app.cratarr

import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Test

/** LC11's device half (SCENARIOS-DC1b): a kept playlist's track held but hidden (Cratarr's kept answer marks it `hidden`: every copy
 *  in a library this device switched off) stays on the phone. Kept's pass holds it as any other of the item's tracks, so nothing
 *  removes its file; with the switch on again it plays with no new download. A guard: the pass held every listed track before. */
class KeptHiddenTest {
    private val alice = "@alice"
    private val late = KeptHolds.held(alice, "playlist:cratarr/pl-late")
    private fun key(t: JSONObject) = "${t.optString("source")}/${t.optString("id")}"
    private fun track(id: String, hidden: Boolean = false) = JSONObject().put("source", "cratarr").put("id", id).apply { if (hidden) put("hidden", true) }

    @Test
    fun a_kept_playlists_hidden_tracks_stay_on_the_device() {
        // Late as Cratarr answers it with IN off: tr-203 (Signal, only in IN) held but hidden; a Bandcamp preview is never kept.
        val answer = JSONArray(listOf(track("tr-91"), track("tr-423"), track("tr-203", hidden = true), JSONObject().put("source", Previews.SOURCE).put("id", "p-1")))
        val held = KeptHolds.heldOf(answer, ::key)
        assertEquals("(a) every line of Late but the preview, the hidden one too, in its order", listOf("cratarr/tr-91", "cratarr/tr-423", "cratarr/tr-203"), held.map { it.first })
        // The phone holds all three files from before the switch; the pass after it removes none of them.
        val holders = mutableMapOf("cratarr/tr-91" to mutableSetOf(late), "cratarr/tr-423" to mutableSetOf(late), "cratarr/tr-203" to mutableSetOf(late))
        val wanted = held.associate { (k, _) -> k to setOf(late) }
        assertEquals("(a) nothing removed: tr-203's file stays", emptyList<String>(), KeptHolds.afterPass(holders, wanted))
        assertEquals(setOf(late), holders["cratarr/tr-203"])
        // (d) IN on again: the answer marks nothing hidden, and the same file is held, with nothing to fetch or remove.
        val again = JSONArray(listOf(track("tr-91"), track("tr-423"), track("tr-203")))
        val heldAgain = KeptHolds.heldOf(again, ::key).associate { (k, _) -> k to setOf(late) }
        assertEquals(emptyList<String>(), KeptHolds.afterPass(holders, heldAgain))
        assertEquals(holders.keys, heldAgain.keys)
    }
}
