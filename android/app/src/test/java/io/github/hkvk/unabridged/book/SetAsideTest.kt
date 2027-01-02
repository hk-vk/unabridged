package io.github.hkvk.unabridged.book

import io.github.hkvk.unabridged.MINUTE
import io.github.hkvk.unabridged.audible.AudibleBook
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

class SetAsideTest {
    @get:Rule
    val folder = TemporaryFolder()

    private val file get() = folder.root.resolve("set-aside.json")

    private fun setAside() = SetAsideBooks(
        JsonFile(file, SetAside.serializer()),
        CoroutineScope(Dispatchers.Unconfined),
        Dispatchers.Unconfined,
    )

    private fun book(id: String, heardAt: Long? = null, parent: String? = null) = Listing(
        id, "Title $id", "Author", "", 50 * MINUTE, addedAt = 0, heardAt?.let { Place(MINUTE, it) }, book = null,
        audible = AudibleBook(id, id, null, emptyList(), emptyList(), emptyList(), 50 * MINUTE, null, 0f, false, 0, true, parentAsin = parent),
    )

    private val books = listOf(book("new"), book("latest", 9), book("begun", 5), book("audible:SHOW"), book("fresh"))
    private val shelf = Shelf(books, listOf(book("episode", 7, parent = "SHOW"), book("older", 6, parent = "SHOW")))

    private fun List<Listing>.ids() = map { it.id }

    @Test
    fun `what was set aside survives a restart`() {
        assertEquals(SetAside(), setAside().all.value)
        setAside().run {
            remove("one")
            remove("two")
            hide(listOf("two", "three", "four"))
            bringBack("one")
            showAgain(listOf("three", "four"))
        }
        assertEquals(SetAside(removed = setOf("two"), hidden = setOf("two")), setAside().all.value)
        setAside().forget("two")
        assertEquals(SetAside(), setAside().all.value)
    }

    @Test
    fun `a book that was never removed can be played without a write`() {
        setAside().bringBack("one")
        assertFalse(file.exists())
    }

    @Test
    fun `a removed book leaves continue listening and stays in the library`() {
        assertEquals(listOf("latest", "episode", "begun"), shelf.cards.ids())
        val removed = shelf.copy(aside = SetAside(removed = setOf("latest", "episode")))
        // The podcast's older episode doesn't take the place of the one removed.
        assertEquals(listOf("begun"), removed.cards.ids())
        assertFalse(removed.continues("latest"))
        assertTrue(removed.continues("begun"))
        assertEquals(books, removed.shown)
        assertEquals(listOf("latest", "begun"), LibraryView(filter = Filter.InProgress).run { of(from(removed)) }.ids())
        assertEquals(MINUTE, removed.shown.first { it.id == "latest" }.positionMs)
    }

    @Test
    fun `with everything removed the newest books stand in`() {
        val removed = shelf.copy(aside = SetAside(removed = setOf("latest", "episode", "begun")))
        assertFalse(removed.started)
        assertEquals(books.ids(), removed.cards.ids())
    }

    @Test
    fun `a hidden book is only found by searching and under Hidden`() {
        val hidden = shelf.copy(aside = SetAside(hidden = setOf("latest", "new", "audible:SHOW")))
        assertEquals(listOf("begun", "fresh"), hidden.shown.ids())
        // The podcast takes its episodes with it.
        assertEquals(listOf("begun"), hidden.cards.ids())
        assertEquals(listOf("begun", "fresh"), hidden.upNext("done").ids())
        assertEquals(listOf("latest"), hidden.matching("latest").ids())
        assertEquals(listOf("begun", "fresh"), LibraryView().run { of(from(hidden)) }.ids())
        assertEquals(listOf("new", "latest", "audible:SHOW"), LibraryView(filter = Filter.Hidden).run { of(from(hidden)) }.ids())
        val both = LibraryView(filter = Filter.Hidden).toggle(Filter.InProgress)
        assertEquals(listOf("latest"), both.of(both.from(hidden)).ids())
        assertEquals(hidden.shown, hidden.fromSource(BookSource.Audible).shown)
    }
}
