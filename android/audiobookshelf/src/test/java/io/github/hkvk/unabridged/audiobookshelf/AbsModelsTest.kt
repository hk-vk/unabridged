package io.github.hkvk.unabridged.audiobookshelf

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class AbsModelsTest {
    @Test
    fun parsesBookAndEpisodeIdsSeparately() {
        val server = "http://audiobookshelf:13378"
        val bookId = absBookId(server, "li_show1")
        val episodeId = absEpisodeId(server, "li_show1", "ep_42")

        assertTrue(isAbsBookId(bookId))
        assertTrue(isAbsBookId(episodeId))

        val bookRef = parseAbsId(bookId)
        assertEquals(AbsRef("audiobookshelf:13378", "li_show1", null), bookRef)
        assertEquals("li_show1", bookRef?.downloadKey)

        val epRef = parseAbsId(episodeId)
        assertEquals(AbsRef("audiobookshelf:13378", "li_show1", "ep_42"), epRef)
        assertEquals("li_show1__ep_42", epRef?.downloadKey)

        // Episode IDs must be filename-safe (no path separators).
        assertTrue('/' !in episodeId)
        assertTrue('/' !in epRef!!.downloadKey)
    }

    @Test
    fun rejectsNonAbsIds() {
        assertNull(parseAbsId("audible:B001"))
        assertNull(parseAbsId("abs:"))
        assertNull(parseAbsId("abs:host:"))
    }
}
