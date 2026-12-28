package io.github.hkvk.unabridged.readalong.engine

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class TimedTextTest {
    private fun piece(from: Long, to: Long, vararg words: Pair<String, Long>) =
        Piece(from, to, words.map { (text, start) -> HeardWord(text, start, start + 50) })

    private val text = TimedText.of(
        listOf(
            piece(60_000, 90_000, "Later" to 61_000),
            piece(0, 30_000, "One" to 100, "two" to 200),
            piece(30_000, 45_000, "three" to 30_300),
        ),
    )

    @Test
    fun `finds the line and word being read`() {
        assertEquals(0, text.lineAt(0))
        assertEquals(0, text.lineAt(30_299))
        assertEquals(1, text.lineAt(30_300))
        assertEquals(-1, text.lines[0].wordAt(99))
        assertEquals(1, text.lines[0].wordAt(250))
    }

    @Test
    fun `knows which parts of the book it has`() {
        assertTrue(text.covers(44_999))
        assertFalse(text.covers(45_000))
        assertEquals(45_000, text.heardUntil(10_000))
        assertEquals(50_000, text.heardUntil(50_000))
        assertTrue(text.covers(60_000))
    }
}
