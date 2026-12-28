package io.github.hkvk.unabridged.readalong.engine

import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

class SavedTextTest {
    @get:Rule
    val folder = TemporaryFolder()

    private val first = Piece(0, 30_000, listOf(HeardWord("“Hello,” she said.", 100, 900)))
    private val second = Piece(30_000, 60_000, emptyList())
    private val file by lazy { folder.root.resolve("book/en.jsonl") }

    @Test
    fun `goes on after a restart`() {
        SavedText(file).add(first)
        SavedText(file).add(second)
        assertEquals(listOf(first, second), SavedText(file).read())
    }

    @Test
    fun `a write that was cut off costs only its own piece`() {
        SavedText(file).add(first)
        file.appendText("""{"from":30000,"to":600""")
        assertEquals(listOf(first), SavedText(file).read())

        SavedText(file).add(second)
        assertEquals(listOf(first, second), SavedText(file).read())
    }

    @Test
    fun `a stream and a later download share their text`() {
        SavedText.of(folder.root, "English", 3_600_000).add(first)
        assertEquals(listOf(first), SavedText.of(folder.root, "English", 3_600_900).read())
        assertEquals("another recording", emptyList<Piece>(), SavedText.of(folder.root, "English", 3_700_000).read())
        assertEquals("another language", emptyList<Piece>(), SavedText.of(folder.root, "French", 3_600_000).read())
    }

    @Test
    fun `a new book has no text`() = assertEquals(emptyList<Piece>(), SavedText(file).read())
}
