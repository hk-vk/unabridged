package io.github.hkvk.unabridged.discord

import io.github.hkvk.unabridged.book.AudioPart
import io.github.hkvk.unabridged.book.Book
import io.github.hkvk.unabridged.book.Chapter
import io.github.hkvk.unabridged.playback.NowPlaying
import org.junit.Assert.assertEquals
import org.junit.Test

class ShareListeningTest {
    private val chapters = listOf(Chapter("One", 0, 60_000), Chapter("Two", 60_000, 120_000))
    private val book = Book("made-up", "Long Winter Light", "Mara Ellison", "", listOf(AudioPart("file", 180_000)), chapters, 0, 0)

    @Test
    fun `tells how far into the chapter and the book it is`() {
        val told = listeningTo(NowPlaying(book, 1, playing = true), 90_000, 1.5f, null, null)
        assertEquals("Two", told.chapter)
        assertEquals(30.0, told.chapterElapsed, 0.0)
        assertEquals(120.0, told.chapterDuration, 0.0)
        assertEquals(90.0, told.bookElapsed, 0.0)
        assertEquals(180.0, told.bookDuration, 0.0)
        assertEquals(1.5f, told.rate)
    }

    @Test
    fun `never leaves the chapter, though the place may be a moment ahead of it`() {
        val told = listeningTo(NowPlaying(book, 0, playing = true), 60_500, 1f, null, null)
        assertEquals(60.0, told.chapterElapsed, 0.0)
    }
}
