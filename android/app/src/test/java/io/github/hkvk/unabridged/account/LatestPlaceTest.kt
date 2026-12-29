package io.github.hkvk.unabridged.account

import io.github.hkvk.unabridged.MINUTE
import io.github.hkvk.unabridged.audible.AudibleBook
import io.github.hkvk.unabridged.audible.Elsewhere
import io.github.hkvk.unabridged.book.Place
import io.github.hkvk.unabridged.testBook
import io.github.hkvk.unabridged.ui.sheet.whereElse
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class LatestPlaceTest {
    private fun shown(here: Place?, there: Elsewhere? = null, finished: Boolean = false, markedAt: Long? = null, progress: Float = 0f) =
        AudibleBook("A", "A", null, emptyList(), emptyList(), emptyList(), 100 * MINUTE, null, progress, finished, 0, true, markedAt = markedAt)
            .listed(null, here, there, null).place

    private val here = Place(10 * MINUTE, updatedAt = 50)
    private val there = Elsewhere(60 * MINUTE, heardAt = 90, bothMoved = false)

    @Test
    fun `the pages show where another device got to since`() {
        assertEquals(Place(60 * MINUTE, 90), shown(here, there))
        assertEquals(Place(60 * MINUTE, 90), shown(null, there))
        assertEquals(Place(60 * MINUTE, 0), shown(null, there.copy(heardAt = null)))
    }

    @Test
    fun `a place that isn't on Audible yet stays in sight`() = assertEquals(here, shown(here, there.copy(bothMoved = true)))

    @Test
    fun `an older place from another device doesn't hide this one`() = assertEquals(here, shown(here, there.copy(heardAt = 40)))

    @Test
    fun `a mark from another device counts here`() {
        assertEquals(true, shown(here, finished = true, markedAt = 90)?.finished)
        assertNull(shown(Place(100 * MINUTE, 50, finished = true), finished = false, markedAt = 90))
    }

    @Test
    fun `a finished book that is played again is in progress`() = assertEquals(here, shown(here, finished = true, markedAt = 40))

    @Test
    fun `without a known place Audible's percentage has to do`() = assertEquals(Place(25 * MINUTE, 0), shown(null, progress = 0.25f))

    @Test
    fun `says where the other device is, and only calls it further when it is`() {
        val place = "in ${testBook.chapters[0].title} at 5:00."
        assertEquals("You’re further along on another device, $place", whereElse(testBook, 5 * MINUTE, 2 * MINUTE))
        assertEquals("On another device, you were $place", whereElse(testBook, 5 * MINUTE, 9 * MINUTE))
    }
}
