package io.github.hkvk.unabridged.book

import io.github.hkvk.unabridged.MINUTE
import io.github.hkvk.unabridged.testBook
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

class PlacesTest {
    @get:Rule
    val folder = TemporaryFolder()

    private fun places() = Places(
        JsonFile(folder.root.resolve("places.json"), Places.serializer),
        CoroutineScope(Dispatchers.Unconfined),
        Dispatchers.Unconfined,
        now = { 7 },
    )

    @Test
    fun `a place survives the app being killed`() {
        places().save(testBook, 12 * MINUTE)
        assertEquals(12 * MINUTE, places().startOf(testBook))
    }

    @Test
    fun `a finished book starts over`() {
        val places = places()
        places.finish(testBook.id, testBook.durationMs)
        assertTrue(places.all.value.getValue(testBook.id).finished)
        assertEquals(0, places.startOf(testBook))
    }

    @Test
    fun `the finished mark can be taken back, and stays so`() {
        places().finish(testBook.id, testBook.durationMs)
        places().startOver(testBook.id)
        // What the account says about it no longer counts.
        val places = places().apply { startFrom(testBook, Place(testBook.durationMs, updatedAt = 0, finished = true)) }
        val book = testBook.listed(places.all.value[testBook.id])
        assertFalse(book.finished)
        assertFalse(book.inProgress)
    }

    @Test
    fun `a finish taken back gives the place from before, and none to a book never started`() {
        val before = places().apply { save(testBook, 12 * MINUTE) }.all.value[testBook.id]
        places().finish(testBook.id, testBook.durationMs)
        places().restore(testBook.id, before)
        assertEquals(12 * MINUTE, places().startOf(testBook))
        places().finish(testBook.id, testBook.durationMs)
        places().restore(testBook.id, null)
        assertTrue(places().all.value.isEmpty())
    }

    @Test
    fun `a place past the end of a shorter file stays in the book`() {
        val places = places()
        places.save(testBook, 99 * MINUTE)
        assertEquals(testBook.durationMs, places.startOf(testBook))
    }

    @Test
    fun `only a place that was heard here holds against one from elsewhere`() {
        val places = places()
        places.startFrom(testBook, Place(3 * MINUTE, updatedAt = 0))
        places.startFrom(testBook, Place(5 * MINUTE, updatedAt = 0))
        assertEquals(5 * MINUTE, places.startOf(testBook))
        places.save(testBook, 2 * MINUTE)
        places.startFrom(testBook, Place(5 * MINUTE, updatedAt = 9))
        assertEquals(2 * MINUTE, places.startOf(testBook))
    }

    @Test
    fun `a damaged file starts empty`() {
        folder.root.resolve("places.json").writeText("{ not json")
        assertEquals(emptyMap<String, Place>(), places().all.value)
    }
}
