package io.github.hkvk.unabridged.book

import io.github.hkvk.unabridged.MINUTE
import io.github.hkvk.unabridged.audible.AudibleBook
import io.github.hkvk.unabridged.audible.Series
import io.github.hkvk.unabridged.testBook
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class ShelfTest {
    private fun account(id: String, addedAt: Long, place: Place? = null) =
        Listing(id, "Title $id", "Author", "Narrator", 50 * MINUTE, addedAt, place, book = null)

    @Test
    fun `books from the phone and the account stand together, newest first`() {
        val shelf = shelf(listOf(testBook), emptyMap(), listOf(account("old", 0), account("new", 2)))
        assertEquals(listOf("new", "test", "old"), shelf.books.map { it.id })
        assertFalse(shelf.started)
        assertEquals(shelf.books, shelf.cards)
    }

    @Test
    fun `a book in both shows once, with its place on this phone`() {
        val places = mapOf("test" to Place(MINUTE, updatedAt = 5))
        val shelf = shelf(listOf(testBook), places, listOf(account("test", 9)))
        assertEquals(testBook, shelf.books.single().book)
        assertEquals(MINUTE, shelf.books.single().positionMs)
    }

    @Test
    fun `the cards are the books in progress, last played first`() {
        val shelf = shelf(
            listOf(testBook),
            mapOf("test" to Place(MINUTE, updatedAt = 5)),
            listOf(account("begun", 9, Place(MINUTE, updatedAt = 0)), account("done", 8, Place(0, 0, finished = true)), account("new", 7)),
        )
        assertTrue(shelf.started)
        assertEquals(listOf("test", "begun"), shelf.cards.map { it.id })
    }

    @Test
    fun `after a book come those in progress, then new ones, never a finished one`() {
        val shelf = shelf(
            emptyList(),
            emptyMap(),
            listOf(
                account("new", 9), account("done", 8, Place(0, 9, finished = true)), account("begun", 7, Place(MINUTE, updatedAt = 1)),
                account("latest", 6, Place(MINUTE, updatedAt = 5)), account("old", 5), account("older", 4),
            ),
        )
        assertEquals(listOf("latest", "begun", "new", "old"), shelf.upNext("done").map { it.id })
        assertEquals(listOf("begun", "new", "old", "older"), shelf.upNext("latest").map { it.id })
    }

    @Test
    fun `search finds every word, in any order and place`() {
        val shelf = shelf(listOf(testBook), emptyMap(), listOf(account("other", 0)))
        assertEquals(listOf("test"), shelf.matching(" narrator sample TEST ").map { it.id })
        assertTrue(shelf.matching("nothing like it").isEmpty())
    }

    @Test
    fun `a series by its name comes in its own order`() {
        fun part(asin: String, number: String?) = account(asin, 0).copy(
            audible = AudibleBook(asin, asin, null, emptyList(), emptyList(), listOf(Series("The Saga", number)), 0, null, 0f, false, 0, true),
        )
        val shelf = shelf(emptyList(), emptyMap(), listOf(part("ten", "10"), part("extra", null), part("two", "2")))
        assertEquals(listOf("two", "ten", "extra"), shelf.matching("the saga").map { it.id })
    }
}
