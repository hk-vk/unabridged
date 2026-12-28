package io.github.hkvk.unabridged.readalong

import org.junit.Assert.assertEquals
import org.junit.Test

class TimedTextTest {
    private val text = TimedText(
        listOf(
            TimedLine(listOf(TimedWord("One", 100), TimedWord("two", 200))),
            TimedLine(listOf(TimedWord("three", 300))),
        ),
    )

    @Test
    fun `finds the line and word being read`() {
        assertEquals(0, text.lineAt(0))
        assertEquals(0, text.lineAt(299))
        assertEquals(1, text.lineAt(300))
        assertEquals(-1, text.lines[0].wordAt(99))
        assertEquals(1, text.lines[0].wordAt(250))
    }
}
