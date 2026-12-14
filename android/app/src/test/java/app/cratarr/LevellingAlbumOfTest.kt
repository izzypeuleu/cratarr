package app.cratarr

import app.cratarr.rules.LevelNeighbour
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

/** Levelling takes a queue track's album and lane as the server and the app's own queue keep them: null when there is none
 *  (a track with no album, Describe's tracks; one no lane put there). Two tracks with no album are never one album. */
class LevellingAlbumOfTest {
    @Test
    fun aTrackWithNoAlbumHasNone() {
        assertNull(levelAlbumOf(AndroidJson("""{"source":"local","id":"7","album_id":null}""")))
        assertNull(levelAlbumOf(AndroidJson("""{"source":"local","id":"7"}""")))
        assertEquals("al-3", levelAlbumOf(AndroidJson("""{"source":"local","id":"7","album_id":"al-3"}""")))
    }

    @Test
    fun aNeighbourWithNoAlbumAndNoLaneIsTakenSo() {
        assertEquals(LevelNeighbour(null, false), levelNeighbourOf(AndroidJson("""{"album_id":null,"lane":null}""")))
        assertEquals(LevelNeighbour("al-3", true), levelNeighbourOf(AndroidJson("""{"album_id":"al-3","lane":"radio"}""")))
    }
}
