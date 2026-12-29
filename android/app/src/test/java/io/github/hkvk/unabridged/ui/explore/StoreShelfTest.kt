package io.github.hkvk.unabridged.ui.explore

import io.github.hkvk.unabridged.account.Fetched
import io.github.hkvk.unabridged.audible.BookDetails
import io.github.hkvk.unabridged.audible.Genre
import io.github.hkvk.unabridged.audible.ReleaseOrder
import java.time.LocalDate
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotSame
import org.junit.Assert.assertSame
import org.junit.Test

class StoreShelfTest {
    private val shelf = StoreShelf(StoreChoice(ReleaseOrder.Newest, language = "english"), Fetched(emptyList(), busy = false))

    private fun book(asin: String, language: String?) = BookDetails(asin, asin, null, emptyList(), emptyList(), emptyList(), null, null, null, language = language)

    @Test
    fun `another language keeps the books, another order or genre asks for new ones`() {
        val books = shelf.books
        shelf.choose(shelf.choice.copy(language = null))
        assertSame(books, shelf.books)
        shelf.choose(shelf.choice.copy(order = ReleaseOrder.Popular))
        val popular = shelf.books
        assertNotSame(books, popular)
        shelf.choose(shelf.choice.copy(genre = Genre("1", "History")))
        assertNotSame(popular, shelf.books)
    }

    @Test
    fun `the same choice again changes nothing`() {
        val (books, grid) = shelf.books to shelf.grid
        shelf.choose(shelf.choice.copy())
        assertSame(books, shelf.books)
        assertSame(grid, shelf.grid)
    }

    @Test
    fun `new books stand under the week they came out`() {
        fun out(asin: String, date: String?) = book(asin, null).copy(releaseDate = date)
        val books = listOf(
            out("soon", "2027-01-02"),
            out("new", "2026-12-22"),
            out("iso", "2026-12-22T00:00:00Z"),
            out("week", "2026-12-21T18:30:00+05:30"),
            out("old", "2026-12-14"),
            out("bad", "invalid"),
            out("unknown", null),
        )
        val weeks = byWeek(books, LocalDate.of(2026, 12, 28)).map { (week, found) -> week to found.map { it.asin } }
        assertEquals(
            listOf(
                "This week" to listOf("soon", "new", "iso"),
                "Last week" to listOf("week"),
                "Earlier" to listOf("old", "bad", "unknown"),
            ),
            weeks,
        )
    }

    @Test
    fun `a language leaves out the others and the unknown`() {
        val books = listOf(book("A", "english"), book("B", "german"), book("C", null))
        assertEquals(listOf("A"), inLanguage(books, "english").map { it.asin })
        assertEquals(books, inLanguage(books, null))
    }
}
