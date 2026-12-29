package io.github.hkvk.unabridged.readalong.engine

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class PlanTest {
    private val hour = listOf(3_600_000L)

    private fun text(vararg heard: Pair<Long, Long>) = TimedText.of(heard.map { (from, to) -> Piece(from, to, emptyList()) })

    @Test
    fun `starts just before the listener with a short piece`() {
        assertEquals(NextPiece(0, 0, 94_000, 114_000, open = true), nextPiece(text(), 100_000, hour))
        assertEquals(NextPiece(0, 0, 0, 20_000, open = true), nextPiece(text(), 2_000, hour))
    }

    @Test
    fun `takes no piece longer than a small phone can hold`() {
        assertEquals(NextPiece(0, 0, 94_000, 109_000, open = true), nextPiece(text(), 100_000, hour, SHORT_PIECE_MS))
        assertEquals(NextPiece(0, 0, 109_000, 124_000, open = true), nextPiece(text(94_000L to 109_000L), 100_000, hour, SHORT_PIECE_MS))
        assertEquals(NextPiece(0, 0, 0, 15_000, open = true), earlierPiece(text(), 0, 100_000, hour, SHORT_PIECE_MS))
    }

    @Test
    fun `goes on where the text ends, up to text that is there already`() {
        val text = text(94_000L to 200_000L, 210_000L to 300_000L)
        assertEquals(NextPiece(0, 0, 200_000, 210_000, open = false), nextPiece(text, 100_000, hour))
    }

    @Test
    fun `leaves out what the listener has passed when it falls behind`() {
        assertEquals(494_000L, nextPiece(text(0L to 100_000L), 500_000, hour)?.fromMs)
    }

    @Test
    fun `stops at the end of a file and goes on in the next`() {
        val files = listOf(100_000L, 50_000L)
        assertEquals(NextPiece(0, 0, 84_000, 100_000, open = false), nextPiece(text(0L to 84_000L), 80_000, files))
        assertEquals(NextPiece(1, 100_000, 100_000, 130_000, open = true), nextPiece(text(0L to 99_500L), 80_000, files))
    }

    @Test
    fun `has nothing left at the end of the book`() {
        assertNull(nextPiece(text(0L to 3_600_000L), 100_000, hour))
        assertNull(nextPiece(text(0L to 3_600_000L), 3_600_000, hour))
    }

    @Test
    fun `every plan makes progress until the book is done`() {
        val files = listOf(61_500L, 400L, 95_000L)
        val pieces = mutableListOf<Piece>()
        while (true) {
            val next = nextPiece(TimedText.of(pieces), 0, files) ?: break
            pieces += Piece(next.fromMs, next.toMs, emptyList())
            assert(pieces.size < 20)
        }
        assertEquals(156_900L, pieces.last().toMs)
    }
}
