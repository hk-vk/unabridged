package io.github.hkvk.unabridged.importing

import io.github.hkvk.unabridged.MINUTE
import io.github.hkvk.unabridged.book.Chapter
import org.junit.Assert.assertEquals
import org.junit.Test

class ChapterListTest {
    @Test
    fun `chapters cover the whole length without gaps`() {
        val chapters = placeChapters(listOf(ChapterMark("Two", 5_000), ChapterMark("One", 1_000), ChapterMark("Late", 99_000)), 9_000)
        assertEquals(listOf(Chapter("One", 0, 5_000), Chapter("Two", 5_000, 4_000)), chapters)
    }

    @Test
    fun `a chapter split across files is one chapter`() {
        val chapters = mergeContinued(listOf(Chapter("Three", 0, 10), Chapter("Three (continued)", 10, 5), Chapter("Four", 15, 5)))
        assertEquals(listOf(Chapter("Three", 0, 15), Chapter("Four", 15, 5)), chapters)
    }

    @Test
    fun `a file with no chapters is cut into parts`() {
        assertEquals(listOf(20 * MINUTE, 20 * MINUTE, 5 * MINUTE), evenParts(45 * MINUTE).map { it.lengthMs })
    }

    @Test
    fun `track numbers and repeated names leave the title`() {
        assertEquals("The Storm", tidyTitle("03 - My Book - The Storm", "My Book", "Someone"))
    }
}
