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
    fun `pending offline marks overlay cached library books on cold start`() {
        val cached = listOf(book("A", finished = false), book("B", finished = true))
        val overlaid = cached.applyingWaitingMarks(mapOf("A" to true, "B" to false))
        assertEquals(listOf(book("A", finished = true), book("B", finished = false)), overlaid)
    }
}
