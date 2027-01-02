package io.github.hkvk.unabridged.book

import io.github.hkvk.unabridged.MINUTE
import io.github.hkvk.unabridged.audible.AudibleBook
import io.github.hkvk.unabridged.audible.Download
import io.github.hkvk.unabridged.testBook
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class PickedTest {
    private fun book(id: String, download: Download? = null, finished: Boolean = false, downloadable: Boolean = true) = Listing(
        id, "Title $id", "Author", "", 50 * MINUTE, addedAt = 0, if (finished) Place(50 * MINUTE, 1, finished = true) else null, book = null,
        audible = AudibleBook(id, id, null, emptyList(), emptyList(), emptyList(), 50 * MINUTE, null, 0f, finished, 0, downloadable),
        download = download,
    )

    private fun List<Listing>.ids() = map { it.id }

    @Test
    fun `only books that can be downloaded and aren't yet are downloaded`() {
        val picked = Picked(
            listOf(
                book("new"), book("stopped", Download.Paused(0.4f, null)), book("coming", Download.Running(0.1f)),
                book("here", Download.Done(9)), book("barred", downloadable = false), testBook.listed(null),
            ),
        )
        assertEquals(listOf("new", "stopped"), picked.toDownload.ids())
        assertEquals(listOf("here"), picked.downloaded.ids())
        assertFalse(picked.removes)
        assertTrue(Picked(listOf(book("here", Download.Done(9)), testBook.listed(null))).removes)
        assertFalse(Picked(listOf(testBook.listed(null))).removes)
    }

    @Test
    fun `the finished mark is taken back only when every book has it`() {
        val mixed = Picked(listOf(book("new"), book("done", finished = true)))
        assertEquals(listOf("new"), mixed.unfinished.ids())
        assertFalse(mixed.unfinishes)
        assertTrue(Picked(listOf(book("done", finished = true))).unfinishes)
        assertFalse(Picked(emptyList()).unfinishes)
    }
}
