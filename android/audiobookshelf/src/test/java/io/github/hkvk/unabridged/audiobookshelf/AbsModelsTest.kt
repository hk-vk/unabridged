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
    fun rejectsNonAbsIds() {
        assertNull(parseAbsId("audible:B001"))
        assertNull(parseAbsId("abs:"))
        assertNull(parseAbsId("abs:host:"))
    }
}
