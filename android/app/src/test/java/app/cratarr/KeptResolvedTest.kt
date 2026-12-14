package app.cratarr

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File

/** UPG.6 on the device (TP11): an artist 0.17 kept by its name is kept by the artist's id once Cratarr's answer says which, its files
 *  staying. The server decides the id (T-NAMES-6); the device only re-keys. */
class KeptResolvedTest {
    private val ann = "@ann"

    @Test
    fun an_item_kept_by_a_name_takes_the_id_cratarr_resolved_it_to() {
        assertEquals("ar-12", KeptHolds.resolvedId("artist", "cratarr", "artist:cratarr/ar-12"))
    }

    /** UPG.10's device half: a label's crate kept by its word (0.17's `crate:label:Warp`) takes the label's id the server resolved it
     *  to (`crate:cratarr/label:la-301`); one the server leaves by its word (two labels of it, or none) stays as it is. */
    @Test
    fun a_label_crate_kept_by_its_word_takes_the_labels_id() {
        assertEquals("label:la-301", KeptHolds.resolvedId("crate", "cratarr", "crate:cratarr/label:la-301"))
        assertNull("the word stays", KeptHolds.resolvedId("crate", "cratarr", null))
        val name = KeptHolds.held(ann, "crate:cratarr/label:Warp")
        val holders = mutableMapOf("cratarr/tr-7" to mutableSetOf(name))
        val id = KeptHolds.held(ann, "crate:cratarr/" + KeptHolds.resolvedId("crate", "cratarr", "crate:cratarr/label:la-301"))
        assertEquals(emptyList<String>(), KeptHolds.afterPass(holders, mapOf("cratarr/tr-7" to setOf(id))))
        assertEquals("its files stay, held by the label's id", setOf(id), holders["cratarr/tr-7"])
    }

    @Test
    fun an_answer_resolving_nothing_or_naming_another_kind_or_source_leaves_the_item_as_it_is() {
        assertNull(KeptHolds.resolvedId("artist", "cratarr", null))
        assertNull(KeptHolds.resolvedId("artist", "cratarr", ""))
        assertNull("another kind", KeptHolds.resolvedId("artist", "cratarr", "album:cratarr/al-3"))
        assertNull("another source", KeptHolds.resolvedId("artist", "cratarr", "artist:jellyfin/ar-12"))
        assertNull("no id", KeptHolds.resolvedId("artist", "cratarr", "artist:cratarr/"))
    }

    /** An item re-keyed to one its account keeps already is that one: the first kept stays, each account's apart. */
    @Test
    fun an_item_resolved_to_one_kept_already_is_that_one() {
        val items = listOf(ann to "artist:cratarr/ar-12", ann to "album:cratarr/al-1", ann to "artist:cratarr/ar-12", "@bo" to "artist:cratarr/ar-12")
        val once = KeptHolds.once(items, { it.first }, { it.second })
        assertEquals(listOf(ann to "artist:cratarr/ar-12", ann to "album:cratarr/al-1", "@bo" to "artist:cratarr/ar-12"), once)
    }

    /** The files stay: the pass after the re-key holds each track by the item's new key, and nothing is let go. */
    @Test
    fun the_files_stay_held_by_the_items_new_key() {
        val name = KeptHolds.held(ann, "artist:cratarr/Miles Davis")
        val holders = mutableMapOf("cratarr/tr-1" to mutableSetOf(name), "cratarr/tr-2" to mutableSetOf(name, KeptHolds.held(ann, Kept.MANUAL)))
        val id = KeptHolds.held(ann, "artist:cratarr/" + KeptHolds.resolvedId("artist", "cratarr", "artist:cratarr/ar-12"))
        val wanted = mapOf("cratarr/tr-1" to setOf(id), "cratarr/tr-2" to setOf(id))
        assertEquals(emptyList<String>(), KeptHolds.afterPass(holders, wanted))
        assertEquals(setOf(id), holders["cratarr/tr-1"])
        assertEquals(setOf(id, KeptHolds.held(ann, Kept.MANUAL)), holders["cratarr/tr-2"])
    }

    /** What needs a device is held to the source: `ask` re-keys each answered item, and the pass keeps each once before its holds
     *  are worked out and the list is saved. */
    @Test
    fun the_sync_re_keys_from_the_answer_and_keeps_each_item_once() {
        val kept = File("src/main/java/app/cratarr/Kept.kt").readText().replace("\r\n", "\n")
        val ask = kept.substringAfter("private fun ask(app: Context").substringBefore("private fun request(")
        assertTrue(ask, ask.contains("KeptHolds.resolvedId(item.kind, item.source, a.optString(\"resolved\").takeIf { a.has(\"resolved\") })?.let { item.id = it }"))
        val pass = kept.substringAfter("private fun syncHere(").substringBefore("val downloads = mutableMapOf")
        assertTrue(pass, pass.contains("KeptHolds.once(items, { it.who }, { it.key })"))
    }
}
