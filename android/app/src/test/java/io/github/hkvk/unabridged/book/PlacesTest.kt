package io.github.hkvk.unabridged.book

import io.github.hkvk.unabridged.MINUTE
import io.github.hkvk.unabridged.testBook
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import org.junit.Assert.assertEquals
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
        places.finish(testBook)
        assertTrue(places.all.value.getValue(testBook.id).finished)
        assertEquals(0, places.startOf(testBook))
    }

    @Test
    fun `a place past the end of a shorter file stays in the book`() {
        val places = places()
        places.save(testBook, 99 * MINUTE)
        assertEquals(testBook.durationMs, places.startOf(testBook))
    }

    @Test
    fun `a damaged file starts empty`() {
        folder.root.resolve("places.json").writeText("{ not json")
        assertEquals(emptyMap<String, Place>(), places().all.value)
    }
}
