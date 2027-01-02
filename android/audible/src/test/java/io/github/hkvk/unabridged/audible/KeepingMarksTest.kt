package io.github.hkvk.unabridged.audible

import org.junit.Assert.assertEquals
import org.junit.Test

class KeepingMarksTest {
    private fun book(asin: String, finished: Boolean, markedAt: Long? = null) =
        AudibleBook(asin, asin, null, emptyList(), emptyList(), emptyList(), 0, null, 0f, finished, 0, true, markedAt = markedAt)

    @Test
    fun `a mark still on its way holds through a refresh, and Audible's stand otherwise`() {
        val ours = listOf(book("A", finished = true, markedAt = 7), book("B", finished = true, markedAt = 8))
        val fetched = listOf(book("A", finished = false), book("B", finished = false, markedAt = 9), book("C", finished = true))
        assertEquals(listOf(ours[0], fetched[1], fetched[2]), fetched.keepingMarks(setOf("A"), ours))
    }

    @Test
    fun `without sync, progress and marks from elsewhere are left out`() {
        val ours = listOf(book("A", finished = false).copy(progress = 0.2f), book("B", finished = true, markedAt = 8))
        val fetched = listOf(
            book("A", finished = true, markedAt = 9).copy(title = "New title", progress = 1f),
            book("B", finished = false, markedAt = 9),
            book("C", finished = true, markedAt = 9).copy(progress = 1f),
        )
        val kept = listOf(ours[0].copy(title = "New title"), ours[1], book("C", finished = false))
        assertEquals(kept, fetched.keepingProgress(ours))
    }

    @Test
    fun `pending offline marks overlay cached library books on cold start`() {
        val cached = listOf(book("A", finished = false), book("B", finished = true))
        val overlaid = cached.applyingWaitingMarks(mapOf("A" to true, "B" to false))
        assertEquals(listOf(book("A", finished = true), book("B", finished = false)), overlaid)
    }
}
