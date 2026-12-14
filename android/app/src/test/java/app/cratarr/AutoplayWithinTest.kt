package app.cratarr

import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File

/** UPG.7 on the device (TP11): Autoplay within an artist is the server's state's, taken whole, so the artist's id comes along with its
 *  name; the device's rules read the id (rules-ffi, T-DC3-22). Nothing here picks a field out of it. */
class AutoplayWithinTest {
    private fun source(name: String) = File("src/main/java/app/cratarr/$name").readText().replace("\r\n", "\n")

    private val within = """{"kind":"artist","source":"cratarr","name":"Jimi Hendrix","id":"ar-12"}"""

    /** A Player/Context runs in no unit test: the lines are held to the source, each taking or giving the object whole. */
    @Test
    fun a_within_is_taken_from_the_command_kept_and_reported_whole() {
        val command = source("Radio.kt").substringAfter("fun command(context: Context, player: Player, m: JSONObject) {\n        val mode = m.optString(\"mode\")")
        assertTrue("the command's", command.contains("else -> m.optJSONObject(\"within\")?.toString()"))
        val prefs = source("Prefs.kt").substringAfter("var autoplay: Autoplay.State?").substringBefore("\n    }\n")
        assertTrue("read back", prefs.contains("o.optJSONObject(\"within\")?.toString(),"))
        assertTrue("kept", prefs.contains(".put(\"within\", value.within?.let { org.json.JSONObject(it) } ?: org.json.JSONObject.NULL)"))
        assertTrue("reported and asked", source("Radio.kt").split(".put(\"within\", a.within?.let { JSONObject(it) } ?: JSONObject.NULL)").size == 3)
    }

    /** What whole means for the id: through the command, the kept settings and the report, as those lines do it. */
    @Test
    fun an_artists_id_comes_through_with_its_name() {
        val command = JSONObject().put("mode", "similar").put("within", JSONObject(within))
        val taken = command.optJSONObject("within")?.toString()
        val kept = JSONObject().put("within", taken?.let { JSONObject(it) } ?: JSONObject.NULL).toString()
        val read = JSONObject(kept).optJSONObject("within")?.toString()
        val told = JSONObject().put("within", read?.let { JSONObject(it) } ?: JSONObject.NULL).getJSONObject("within")
        assertEquals("ar-12", told.getString("id"))
        assertEquals("Jimi Hendrix", told.getString("name"))
    }
}
