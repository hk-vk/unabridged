package io.github.hkvk.unabridged.readinglog

import io.github.hkvk.unabridged.audible.AudibleBook
import io.github.hkvk.unabridged.book.Listing
import io.github.hkvk.unabridged.book.Place
import io.github.hkvk.unabridged.playback.NowPlaying
import io.github.hkvk.unabridged.testBook
import java.time.ZoneOffset
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.test.advanceTimeBy
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

@OptIn(ExperimentalCoroutinesApi::class)
class LogListeningTest {
    private fun audible(podcast: Boolean = false) =
        AudibleBook("B1", "Dune", null, listOf("Frank Herbert"), emptyList(), emptyList(), 1, null, 0f, false, 0, true, podcast = podcast)

    @Test
    fun `the log hears of a book while it plays and once when it stops`() = runTest {
        val now = MutableStateFlow<NowPlaying?>(NowPlaying(testBook, 0, playing = false))
        val heard = mutableListOf<Boolean>()
        backgroundScope.launch { logListening(now, { 0 }) { _, _, settled -> heard += settled } }
        runCurrent()
        assertEquals("a book that is only open says nothing", emptyList<Boolean>(), heard)

        now.value = NowPlaying(testBook, 0, playing = true)
        advanceTimeBy(45_000)
        assertEquals(listOf(false, false), heard)
        // A new chapter isn't news.
        now.value = NowPlaying(testBook, 1, playing = true)
        runCurrent()
        assertEquals(listOf(false, false), heard)

        now.value = NowPlaying(testBook, 1, playing = false)
        advanceTimeBy(90_000)
        assertEquals(listOf(false, false, true), heard)
    }

    @Test
    fun `another book on top of it ends the first where it was`() = runTest {
        val other = testBook.copy(id = "other")
        val now = MutableStateFlow<NowPlaying?>(NowPlaying(testBook, 0, playing = true))
        var position = 5_000L
        val heard = mutableListOf<Triple<String, Long, Boolean>>()
        backgroundScope.launch { logListening(now, { position }) { book, place, settled -> heard += Triple(book.book.id, place, settled) } }
        runCurrent()
        position = 90_000
        now.value = NowPlaying(other, 0, playing = true)
        runCurrent()
        assertEquals(listOf(Triple(testBook.id, 5_000L, false), Triple(testBook.id, 5_000L, true), Triple("other", 90_000L, false)), heard)
        now.value = null
        runCurrent()
        assertEquals(Triple("other", 90_000L, true), heard.last())
    }

    @Test
    fun `a book goes by its number on Audible, and a podcast isn't a book`() {
        assertEquals("B1", heardBook("audible:B1", "Dune", "Frank Herbert", 1, audible(), null)?.asin)
        assertNull(heardBook("audible:B1", "Dune", "Frank Herbert", 1, audible(podcast = true), null))
        assertNull(heardBook("mine", "Dune", "Frank Herbert", 1, null, null)?.asin)
    }

    @Test
    fun `the list has the books that were started`() {
        fun book(id: String, place: Place?) = Listing(id, id, "", "", 100, 0, place, null)
        val list = shelfBooks(
            listOf(book("new", null), book("half", Place(50, 0)), book("done", Place(100, 1_798_700_000_000, finished = true)), book("back at the start", Place(0, 5))),
            ZoneOffset.UTC,
        )
        assertEquals(listOf("half" to null, "done" to "2026-12-31"), list.map { it.title to it.day })
        assertEquals(listOf(false, true), list.map { it.finished })
    }
}
