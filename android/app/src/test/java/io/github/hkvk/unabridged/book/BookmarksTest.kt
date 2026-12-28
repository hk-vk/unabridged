package io.github.hkvk.unabridged.book

import io.github.hkvk.unabridged.MINUTE
import io.github.hkvk.unabridged.testBook
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

class BookmarksTest {
    @get:Rule
    val folder = TemporaryFolder()
    private var time = 0L

    private fun bookmarks() = Bookmarks(
        JsonFile(folder.root.resolve("bookmarks.json"), Bookmarks.serializer),
        CoroutineScope(Dispatchers.Unconfined),
        Dispatchers.Unconfined,
        now = { ++time },
    )

    private fun Bookmarks.minutes() = all.value.map { it.positionMs / MINUTE }

    @Test
    fun `bookmarks survive a restart, newest first, with their chapter`() {
        bookmarks().run {
            add(testBook, 40 * MINUTE)
            add(testBook, 12 * MINUTE)
        }
        assertEquals(listOf(12L, 40L), bookmarks().minutes())
        assertEquals(listOf("Middle", "Closing"), bookmarks().all.value.map { it.chapter })
    }

    @Test
    fun `the same moment is kept once`() {
        val bookmarks = bookmarks()
        bookmarks.add(testBook, MINUTE)
        bookmarks.add(testBook, MINUTE + 900)
        bookmarks.add(testBook.copy(id = "other"), MINUTE)
        assertEquals(2, bookmarks.all.value.size)
    }

    @Test
    fun `a removed bookmark comes back where it was`() {
        val bookmarks = bookmarks()
        repeat(3) { bookmarks.add(testBook, it * MINUTE) }
        val before = bookmarks.all.value
        bookmarks.remove(before[1])
        assertEquals(listOf(2L, 0L), bookmarks.minutes())
        bookmarks.put(before[1])
        assertEquals(before, bookmarks.all.value)
    }

    @Test
    fun `a book taken off the shelf takes its bookmarks along`() {
        val bookmarks = bookmarks()
        bookmarks.add(testBook, MINUTE)
        bookmarks.add(testBook.copy(id = "other"), MINUTE)
        bookmarks.forget(testBook.id)
        assertEquals(listOf("other"), bookmarks.all.value.map { it.bookId })
    }
}
