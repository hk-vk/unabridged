package io.github.hkvk.unabridged.audible

import kotlinx.serialization.json.Json
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Test

class WantedTest {
    private val book = Wanted("The Hobbit", totalBytes = 1_000)

    @Test
    fun `a lost connection is always tried again`() {
        assertEquals(book, book.toTryAgain(Problem.Offline))
    }

    @Test
    fun `a busy Audible is tried again a few times`() {
        var tried: Wanted? = book
        repeat(4) { tried = tried?.toTryAgain(Problem.Busy) }
        assertNotNull(tried)
        assertNull(tried?.toTryAgain(Problem.Busy))
    }

    @Test
    fun `what only the listener can solve waits for them`() {
        for (problem in listOf(Problem.SignedOut, Problem.NotAvailable, Problem.NoSpace, Problem.Other)) {
            assertNull(book.toTryAgain(problem))
        }
    }

    @Test
    fun `after a restart it stands where the file on the phone ends`() {
        assertEquals(Download.Waiting(0.25f), book.restored(fetchedBytes = 250, scheduled = true))
        assertEquals(Download.Paused(0.25f, null), book.restored(fetchedBytes = 250, scheduled = false))
        assertEquals(Download.Paused(1f, null), book.restored(fetchedBytes = 1_200, scheduled = false))
        assertEquals(Download.Paused(0f, null), Wanted("Unknown size").restored(fetchedBytes = 250, scheduled = false))
    }

    @Test
    fun `after a restart it says what stopped it, but not that the sign-in had expired`() {
        val full = book.copy(problem = Problem.NoSpace)
        assertEquals(Download.Paused(0f, Problem.NoSpace), full.restored(0, scheduled = false))
        val signedOut = book.copy(problem = Problem.SignedOut)
        assertEquals(Download.Paused(0f, null), signedOut.restored(0, scheduled = false))
    }

    @Test
    fun `pausing keeps how much was fetched`() {
        assertEquals(0.4f, fractionOf(Download.Waiting(0.4f)))
        assertEquals(1f, fractionOf(Download.Preparing(0.1f)))
        assertEquals(0f, fractionOf(null))
    }

    @Test
    fun `a download remembered before there was a choice goes on in the best quality`() {
        val saved = """{"B1":{"title":"The Hobbit","totalBytes":1000}}"""
        assertEquals(SoundQuality.High, Json.decodeFromString(Wanted.serializer, saved).getValue("B1").quality)
    }

    @Test
    fun `needed bytes are read from a no-space message`() {
        assertEquals(942_134_528L, parseNeededBytes("no space: 942134528 bytes needed, 512000000 free"))
        assertEquals(123_456L, parseNeededBytes("123456 bytes needed, 0 free"))
        assertNull(parseNeededBytes("No space left on device"))
        assertNull(parseNeededBytes(null))
    }
}
