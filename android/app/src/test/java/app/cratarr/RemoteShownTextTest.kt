package app.cratarr

import org.junit.Assert.assertEquals
import org.junit.Test

/** A remote player's notification says what the server says of its track, and nothing for what it leaves out: its queue
 *  track's `artist` and `album` are null when unknown (playon_base.rs QueueTrack). */
class RemoteShownTextTest {
    @Test
    fun androidsJsonGivesANullAsItsText() {
        // The premise: what makes the app's reads differ on a phone.
        assertEquals("null", AndroidJson("""{"artist":null}""").optString("artist"))
    }

    @Test
    fun anUnknownArtistOrAlbumIsNotTheWordNull() {
        val track = AndroidJson("""{"source":"local","id":"7","name":"Song","artist":null,"album":null}""")
        val view = AndroidJson("""{"title":"Song","artist":null,"album":null}""")
        assertEquals(Triple("Song", "", ""), shownText(track, view))
    }

    @Test
    fun theViewsWordsWhenTheTrackHasNone() {
        val track = AndroidJson("""{"source":"local","id":"7","name":"","artist":null,"album":null}""")
        val view = AndroidJson("""{"title":"Song","artist":"Someone","album":"Their record"}""")
        assertEquals(Triple("Song", "Someone", "Their record"), shownText(track, view))
    }
}
