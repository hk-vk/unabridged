package io.github.hkvk.unabridged.ui.settings

import io.github.hkvk.unabridged.audible.Download
import io.github.hkvk.unabridged.book.Listing
import org.junit.Assert.assertEquals
import org.junit.Test

class DownloadedBooksTest {
    private fun book(id: String, download: Download?) = Listing(id, id, "", "", 1, 0, null, null, download = download)

    @Test
    fun `only books that are whole on the phone are listed, the largest first`() {
        val books = listOf(
            book("small", Download.Done(5)), book("streamed", null), book("half", Download.Running(0.5f)), book("large", Download.Done(9)),
        )
        assertEquals(listOf("large", "small"), downloadedBooks(books).map { it.id })
    }
}
