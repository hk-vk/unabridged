package io.github.hkvk.unabridged.ui.pages

import io.github.hkvk.unabridged.audible.BookDetails
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class SearchFilterTest {
    private fun storeItem(
        asin: String,
        audiobook: Boolean = true,
        podcast: Boolean = false,
        included: Boolean = false,
        language: String? = "english",
        lengthMs: Long? = 300 * 60_000L,
    ) = BookDetails(
        asin = asin,
        title = asin,
        subtitle = null,
        authors = listOf("Author"),
        narrators = emptyList(),
        series = emptyList(),
        lengthMs = lengthMs,
        coverUrl = null,
        largeCoverUrl = null,
        language = language,
        audiobook = audiobook,
        podcast = podcast,
        included = included,
    )

    @Test
    fun `audiobooks filter hides podcasts and other non-book audio`() {
        val items = listOf(
            storeItem("BOOK"),
            storeItem("PLUS", included = true),
            storeItem("POD", audiobook = false, podcast = true, included = true),
            storeItem("SHOW", audiobook = false, podcast = false),
        )

        assertEquals(listOf("BOOK", "PLUS"), filterStoreResults(items, SearchFilter.Audiobooks, null).map { it.asin })
        assertEquals(listOf("BOOK", "PLUS", "POD", "SHOW"), filterStoreResults(items, SearchFilter.All, null).map { it.asin })
        assertEquals(listOf("PLUS"), filterStoreResults(items, SearchFilter.Included, null).map { it.asin })
        assertEquals(listOf("POD"), filterStoreResults(items, SearchFilter.Podcasts, null).map { it.asin })
    }

    @Test
    fun `language filter narrows store results alongside type filter`() {
        val items = listOf(
            storeItem("EN", language = "english"),
            storeItem("DE", language = "german"),
            storeItem("POD_EN", audiobook = false, podcast = true, language = "english"),
        )

        assertEquals(listOf("EN"), filterStoreResults(items, SearchFilter.Audiobooks, "english").map { it.asin })
        assertEquals(listOf("DE"), filterStoreResults(items, SearchFilter.Audiobooks, "german").map { it.asin })
        assertEquals(listOf("EN", "POD_EN"), filterStoreResults(items, SearchFilter.All, "english").map { it.asin })
    }

    @Test
    fun `storeResultNote summarises duration, included flag, and non-book type`() {
        assertEquals("5 hr", storeResultNote(storeItem("BOOK", lengthMs = 300 * 60_000L)))
        assertEquals("5 hr · Included", storeResultNote(storeItem("PLUS", included = true, lengthMs = 300 * 60_000L)))
        assertEquals("Podcast · 45 min", storeResultNote(storeItem("POD", audiobook = false, podcast = true, lengthMs = 45 * 60_000L)))
        assertEquals("Other audio", storeResultNote(storeItem("SHOW", audiobook = false, podcast = false, lengthMs = null)))
        assertNull(storeResultNote(storeItem("EMPTY", lengthMs = null)))
    }
}
