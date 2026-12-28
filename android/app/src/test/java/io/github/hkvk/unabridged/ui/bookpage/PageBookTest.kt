package io.github.hkvk.unabridged.ui.bookpage

import io.github.hkvk.unabridged.MINUTE
import io.github.hkvk.unabridged.account.inWords
import io.github.hkvk.unabridged.audible.AudibleBook
import io.github.hkvk.unabridged.audible.BookDetails
import io.github.hkvk.unabridged.audible.Download
import io.github.hkvk.unabridged.audible.Problem
import io.github.hkvk.unabridged.audible.Series
import io.github.hkvk.unabridged.book.Listing
import io.github.hkvk.unabridged.book.Place
import io.github.hkvk.unabridged.testBook
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class PageBookTest {
    private val audible = AudibleBook("A", "A Test Book", null, emptyList(), emptyList(), emptyList(), 50 * MINUTE, null, 0f, false, 0, true)
    private val away = Listing("audible:A", "A Test Book", "Author", "Narrator", 50 * MINUTE, 0, null, null, audible)
    private val here = away.copy(book = testBook)
    private val started = Place(20 * MINUTE, 1)

    private fun words(book: Listing, online: Boolean = true) = whereWords(book, 1f, online)

    @Test
    fun `the main button says what pressing it does`() {
        assertEquals("Play", playLabel(away))
        assertEquals("Resume", playLabel(away.copy(place = started)))
        assertEquals("Listen again", playLabel(away.copy(place = Place(0, 1, finished = true))))
    }

    @Test
    fun `only a book that isn't here needs a connection`() {
        assertEquals("Not on this phone. Plays over your connection.", words(away))
        assertEquals("Not on this phone. It needs a connection to play.", words(away, online = false))
        assertEquals("40%, 30 min left. It needs a connection to play.", words(away.copy(place = started), online = false))
        assertEquals("40%, 30 min left", words(here.copy(place = started), online = false))
        assertEquals("On this phone.", words(here, online = false))
        assertEquals("From your own files.", words(here.copy(audible = null)))
    }

    @Test
    fun `says how a download is going until the book is here`() {
        assertEquals("Downloading, 62%. You can listen meanwhile.", words(away.copy(place = started, download = Download.Running(0.62f))))
        assertEquals("Download paused at 40%.", words(away.copy(download = Download.Paused(0.4f, null))))
        assertEquals(Problem.Busy.inWords(), words(away.copy(download = Download.Paused(0.4f, Problem.Busy))))
        assertEquals("On this phone.", words(here.copy(download = Download.Done(1))))
    }

    @Test
    fun `a finished book says when, if that is known`() {
        assertEquals("Finished. On this phone.", words(here.copy(place = Place(50 * MINUTE, 0, finished = true))))
        assertEquals("Finished on 15 June 2023. Not on this phone.", words(away.copy(place = Place(50 * MINUTE, 1_686_830_400_000, finished = true))))
    }

    @Test
    fun `the short list keeps the current chapter in sight`() {
        assertEquals(0..2, chaptersShown(7, -1, all = false))
        assertEquals(2..4, chaptersShown(7, 3, all = false))
        assertEquals(4..6, chaptersShown(7, 6, all = false))
        assertEquals(0..1, chaptersShown(2, 1, all = false))
        assertEquals(0..6, chaptersShown(7, 3, all = true))
    }

    @Test
    fun `shows what is known, and nothing for a book nobody knows`() {
        val details = BookDetails("A", "A Test Book", "Sub", listOf("Author"), emptyList(), listOf(Series("Tides", "2")), 50 * MINUTE, null, null, releaseDate = "2025-11-04", publisher = "House")
        val store = pageBook("audible:A", null, details, emptyList())!!
        assertEquals(
            listOf("Length" to "50 min", "Series" to "Tides, book 2", "Released" to "4 November 2025", "Publisher" to "House"),
            factsOf(store),
        )
        assertEquals(listOf("Length" to "50 min"), factsOf(pageBook("x", here.copy(audible = null), null, emptyList())!!))
        assertNull(pageBook("x", null, null, emptyList()))
    }
}
