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

    private fun waiting(atMs: Long, updatedAt: Long, listened: Long = 0, item: String = "li_1") =
        QueuedLocalSession("$item-$updatedAt", item, null, 600, atMs, listened, atMs, updatedAt, updatedAt)

    @Test
    fun undoneMarkWinsOverTheMarkThatFailsAfterIt() {
        val listened = listOf(waiting(200, updatedAt = 1, listened = 30))
        for (order in listOf(listOf(waiting(600, 2), waiting(200, 3)), listOf(waiting(200, 3), waiting(600, 2)))) {
            val queue = order.fold(listened) { queue, entry -> queue.adding(entry) }
            assertEquals(listOf(Triple(200L, 30L, 3L)), queue.map { Triple(it.currentTimeMs, it.timeListenedSecs, it.updatedAtMs) })
        }
    }

    @Test
    fun finishedBookIsNotWhereItStopped() {
        for (order in listOf(listOf(waiting(600, 2), waiting(200, 2)), listOf(waiting(200, 1), waiting(600, 2)), listOf(waiting(600, 2), waiting(200, 1)))) {
            assertEquals(listOf(600L), order.fold(emptyList<QueuedLocalSession>()) { queue, entry -> queue.adding(entry) }.map { it.currentTimeMs })
        }
    }

    @Test
    fun sentMarkCorrectsAWaitingOneAndAddsNone() {
        val queue = listOf(waiting(600, 2)).adding(waiting(200, 3), onlyWaiting = true)
        assertEquals(listOf(200L), queue.map { it.currentTimeMs })
        assertEquals(queue, queue.adding(waiting(50, 4, item = "li_2"), onlyWaiting = true))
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
    fun aFinishedBookKeptAtAPlaceIsInProgressAgain() {
        val done = AbsBook(
            serverUrl = "https://books.example.com", itemId = "li_1", libraryId = "lib", title = "", author = "", narrator = "",
            series = emptyList(), description = null, durationMs = 600_000, addedAt = 0, updatedAt = 0, sizeBytes = 0, hasCover = false,
            podcast = false, hasEbook = false, chapters = emptyList(), finished = true, progressUpdatedAt = 1,
        )
        for (book in listOf(done, done.copy(episodeId = "ep_1"))) {
            val again = book.keptAt(60_000, 600_000, now = 2)
            assertEquals(Triple(60_000L, false, 2L), Triple(again.positionMs, again.finished, again.progressUpdatedAt))
            // Its last ten seconds are still the end, and being there doesn't finish a book by itself.
            assertTrue(book.keptAt(590_000, 600_000, now = 2).finished)
            assertTrue(!book.copy(finished = false).keptAt(590_000, 600_000, now = 2).finished)
        }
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
