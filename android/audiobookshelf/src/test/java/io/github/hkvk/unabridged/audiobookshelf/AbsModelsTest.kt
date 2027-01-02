package io.github.hkvk.unabridged.audiobookshelf

import io.github.hkvk.unabridged.audiobookshelf.bridge.AbsBookmark
import io.github.hkvk.unabridged.audiobookshelf.bridge.AbsMediaProgress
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
    fun anUnsyncedPodcastTakesNoPlacesFromTheServer() {
        val heard = AbsMediaProgress(
            itemId = "li_show", episodeId = "ep_1", durationMs = 60_000uL, positionMs = 30_000uL, finished = false, updatedAtMs = 5L,
            finishedAtMs = null,
        )
        assertEquals(mapOf("ep_1" to heard), listOf(heard).inEpisodesOf("li_show", synced = true))
        assertTrue(listOf(heard).inEpisodesOf("li_show", synced = false).isEmpty())
    }

    @Test
    fun aDeletedBookmarkLeavesTheSavedCopy() {
        fun mark(item: String, at: Long) = AbsBookmark(itemId = item, timeMs = at.toULong(), title = "", createdAtMs = 0L)
        val saved = mapOf("a" to listOf(mark("a", 1), mark("a", 2)), "b" to listOf(mark("b", 1)))
        assertEquals(mapOf("a" to listOf(mark("a", 2)), "b" to listOf(mark("b", 1))), saved.without("a", 1))
    }

    @Test
    fun rejectsNonAbsIds() {
        assertNull(parseAbsId("audible:B001"))
        assertNull(parseAbsId("abs:"))
        assertNull(parseAbsId("abs:host:"))
    }
}
