package io.github.hkvk.unabridged.book

import io.github.hkvk.unabridged.MINUTE
import io.github.hkvk.unabridged.audiobookshelf.AbsBook
import io.github.hkvk.unabridged.testBook
import org.junit.Assert.assertEquals
import org.junit.Test

class LibraryViewTest {
    private fun book(id: String, title: String, author: String, minutes: Int, place: Place? = null) =
        Listing(id, title, author, "", minutes * MINUTE, addedAt = 0, place, book = null)

    private fun absBook(id: String, title: String, podcast: Boolean = false) = AbsBook(
        serverUrl = "https://books.example.com",
        itemId = id,
        libraryId = "lib-1",
        title = title,
        author = "Author",
        narrator = "Narrator",
        series = emptyList(),
        description = null,
        durationMs = 60 * MINUTE,
        addedAt = 0,
        updatedAt = 0,
        sizeBytes = 0,
        hasCover = false,
        podcast = podcast,
        hasEbook = false,
        chapters = emptyList(),
    )

    private val books = listOf(
        book("1", "The Martian", "Andy Weir", 650, Place(0, updatedAt = 10, finished = true)),
        book("2", "A Wizard of Earthsea", "Ursula K. Le Guin, Someone Else", 440),
        book("3", "dune", "Frank Herbert", 1260, Place(MINUTE, updatedAt = 20)),
        book("4", "Old Notes", "", 5, Place(0, updatedAt = 5)),
        testBook.listed(null).copy(id = "5", title = "Zebra", author = "Zed"),
    )

    private fun order(sort: Sort) = LibraryView(sort).of(books).joinToString("") { it.id }
    private fun kept(filter: Filter) = LibraryView(filter = filter).of(books).joinToString("") { it.id }

    @Test
    fun `each order puts books where a listener looks`() {
        assertEquals("12345", order(Sort.Added))
        assertEquals("31425", order(Sort.Listened))
        assertEquals("31425", order(Sort.Title))
        assertEquals("23154", order(Sort.Author))
        assertEquals("31254", order(Sort.Length))
    }

    @Test
    fun `filters keep the books they name`() {
        assertEquals("12345", kept(Filter.All))
        assertEquals("3", kept(Filter.InProgress))
        assertEquals("1", kept(Filter.Finished))
        // A book taken back to its beginning counts as not started.
        assertEquals("245", kept(Filter.NotStarted))
        assertEquals("5", kept(Filter.OnThisPhone))
        assertEquals("12345", kept(Filter.YourFiles))
    }

    @Test
    fun `audiobookshelf books are excluded from your files and filtered by source`() {
        val absItem = absBook("li-1", "Server Book")
        val absPodcast = absBook("li-2", "Server Podcast", podcast = true)
        val local = book("local", "Phone Book", "Someone", 30)
        val mixed = listOf(
            local,
            Listing(absItem.id, absItem.title, absItem.author, absItem.narrator, absItem.durationMs, 0, null, null, absBook = absItem),
            Listing(absPodcast.id, absPodcast.title, absPodcast.author, absPodcast.narrator, absPodcast.durationMs, 0, null, null, absBook = absPodcast),
        )
        assertEquals(listOf("local"), LibraryView(filter = Filter.YourFiles).of(mixed).map { it.id })
        assertEquals(listOf(absPodcast.id), LibraryView(filter = Filter.Podcasts).of(mixed).map { it.id })
        assertEquals(2, Shelf(mixed).fromSource(BookSource.Audiobookshelf).books.size)
        assertEquals(1, Shelf(mixed).fromSource(BookSource.Local).books.size)
        assertEquals(3, Shelf(mixed).fromSource(null).books.size)
    }
}
