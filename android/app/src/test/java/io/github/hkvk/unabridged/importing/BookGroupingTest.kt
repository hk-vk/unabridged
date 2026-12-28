package io.github.hkvk.unabridged.importing

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Test

class BookGroupingTest {
    private fun file(name: String, album: String = "", track: Int = 0, folder: String = "Books") = AudioFile(
        uri = "$folder/$name", name = name, size = 10, folder = folder, title = "", album = album, author = "",
        narrator = "", disc = 0, track = track, lengthMs = 1_000, marks = emptyList(), artwork = null,
    )

    @Test
    fun `numbered files side by side are one book in order`() {
        val book = draftBooks(listOf(file("Tale 10.mp3"), file("Tale 2.mp3"), file("Tale 1.mp3"))).single()
        assertEquals("Tale", book.title)
        assertEquals(listOf("Books/Tale 1.mp3", "Books/Tale 2.mp3", "Books/Tale 10.mp3"), book.parts.map { it.uri })
        assertEquals(listOf(0L, 1_000L, 2_000L), book.chapters.map { it.startMs })
    }

    @Test
    fun `different names are different books`() {
        assertEquals(2, draftBooks(listOf(file("Tale.m4b"), file("Other.m4b"))).size)
    }

    @Test
    fun `asks about untagged books from one folder, and makes them one in order`() {
        val files = listOf(file("Two.mp3", track = 2, folder = "primary:Dune"), file("One.mp3", track = 1, folder = "primary:Dune"), file("Alone.mp3", folder = "Other"))
        val maybe = maybeOne(files, draftBooks(files)).single()
        assertEquals("Dune", maybe.folder)
        assertEquals(2, maybe.bookIds.size)
        val book = combined(maybe)
        assertEquals("Dune", book.title)
        assertEquals(listOf("One", "Two"), book.chapters.map { it.title })
    }

    @Test
    fun `doesn't ask about books whose albums say they are separate`() {
        val files = listOf(file("a.mp3", album = "Emma"), file("b.mp3", album = "Dune"))
        assertEquals(0, maybeOne(files, draftBooks(files)).size)
    }

    @Test
    fun `the same files make the same book wherever they are`() {
        val id = draftBooks(listOf(file("Tale.m4b"))).single().id
        assertEquals(id, draftBooks(listOf(file("Tale.m4b", folder = "Moved"))).single().id)
        assertNotEquals(id, draftBooks(listOf(file("Other.m4b"))).single().id)
    }
}
