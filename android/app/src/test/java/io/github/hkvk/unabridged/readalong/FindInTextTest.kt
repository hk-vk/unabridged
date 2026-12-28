package io.github.hkvk.unabridged.readalong

import io.github.hkvk.unabridged.book.Chapter
import io.github.hkvk.unabridged.readalong.engine.TimedLine
import io.github.hkvk.unabridged.readalong.engine.TimedText
import io.github.hkvk.unabridged.readalong.engine.TimedWord
import org.junit.Assert.assertEquals
import org.junit.Test

class FindInTextTest {
    private fun line(text: String, fromMs: Long, opens: Boolean = true) =
        TimedLine(text.split(' ').mapIndexed { index, word -> TimedWord(word, fromMs + index * 100, fromMs + index * 100 + 90) }, opens)

    private val text = TimedText.of(
        listOf(line("The boat came", 0), line("home at last.", 1_000, opens = false), line("Nobody saw it, not the boatman, not his dog, and not one of the children.", 2_000)),
        untilMs = 10_000,
    )

    private fun marked(found: Found) = found.text.substring(found.at)

    @Test
    fun `finds words in any case, and those that run over two lines`() {
        assertEquals(listOf("boat", "boat"), text.find("BOAT ").map(::marked))
        val across = text.find("came home").single()
        assertEquals("The boat came home at last.", across.text)
        assertEquals(200L, across.startMs)
    }

    @Test
    fun `shortens a long sentence in front of what it found`() {
        val found = text.find("children").single()
        assertEquals("children", marked(found))
        assertEquals("…not his dog, and not one of the children.", found.text)
    }

    @Test
    fun `marks what it found in the name of a chapter`() {
        val chapters = listOf(Chapter("Opening credits", 0, 1_000), Chapter("The boatman", 1_000, 1_000))
        val found = chapters.find(" BOAT ").single()
        assertEquals("boat", marked(found))
        assertEquals(1_000L, found.startMs)
    }

    @Test
    fun `finds words after or inside a very long one`() {
        val long = "a".repeat(60)
        val text = TimedText.of(listOf(line("See ${long}boat now.", 0)), untilMs = 10_000)
        assertEquals("boat", marked(text.find("boat").single()))
        assertEquals("now", marked(text.find("now").single()))
    }

    @Test
    fun `finds nothing without words to look for`() {
        assertEquals(emptyList<Found>(), text.find("  "))
        assertEquals(emptyList<Found>(), text.find("ship"))
    }
}
