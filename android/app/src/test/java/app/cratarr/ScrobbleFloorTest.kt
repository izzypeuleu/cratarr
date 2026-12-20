package app.cratarr

import org.json.JSONArray
import org.junit.Assert.assertEquals
import org.junit.Test
import java.io.File

/** The device's scrobble floor against the table the server's rule answers (server/rules/tests/vectors/scrobbles.json; 0.19.9
 *  item 17): below 0 there is not known. Red first: every play scrobbled. */
class ScrobbleFloorTest {
    private val rows = JSONArray(File("../../server/rules/tests/vectors/scrobbles.json").readText())

    @Test
    fun aCountedPlayScrobblesAsTheServersTableSays() {
        for (i in 0 until rows.length()) {
            val r = rows.getJSONObject(i)
            val heard = r.getLong("heard_ms").takeIf { it >= 0 }
            val length = r.getLong("length_ms").takeIf { it >= 0 }
            assertEquals(r.getString("name"), r.getBoolean("expected"), ScrobbleFloor.scrobbles(heard, length))
        }
    }
}
