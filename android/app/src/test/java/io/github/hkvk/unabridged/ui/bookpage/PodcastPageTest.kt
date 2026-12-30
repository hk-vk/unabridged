package io.github.hkvk.unabridged.ui.bookpage

import io.github.hkvk.unabridged.account.listed
import io.github.hkvk.unabridged.audible.AudibleBook
import io.github.hkvk.unabridged.audible.Download
import io.github.hkvk.unabridged.audiobookshelf.AbsBook
import io.github.hkvk.unabridged.audiobookshelf.AbsDownload
import io.github.hkvk.unabridged.audiobookshelf.AbsDownloadedPart
import io.github.hkvk.unabridged.ui.pages.progressNote
import io.github.hkvk.unabridged.ui.settings.downloadedBooks
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class PodcastPageTest {
    @Test
    fun distinguishesPodcastShowsFromEpisodesAndBooks() {
        val audibleShow = AudibleBook(
            asin = "B0SHOW1",
            title = "My Podcast",
            subtitle = null,
            authors = listOf("Host"),
            narrators = emptyList(),
            series = emptyList(),
            lengthMs = 0L,
            coverUrl = null,
            progress = 0f,
            finished = false,
            addedAt = 1L,
            downloadable = false,
            podcast = true,
            hasEpisodes = true,
        ).listed(null, null, null, null)

        val audibleEp = AudibleBook(
            asin = "B0EP001",
            title = "Episode 1",
            subtitle = null,
            authors = listOf("My Podcast"),
            narrators = emptyList(),
            series = emptyList(),
            lengthMs = 30 * 60_000L,
            coverUrl = null,
            progress = 0f,
            finished = false,
            addedAt = 0L,
            downloadable = true,
            podcast = true,
            hasEpisodes = false,
            parentAsin = "B0SHOW1",
            releaseDate = "2024-03-05",
        ).listed(null, null, null, Download.Done(12_000_000L))

        val absShow = AbsBook(
            serverUrl = "http://abs.local:13378",
            itemId = "li_pod",
            libraryId = "lib_1",
            title = "Alice Podcast",
            author = "LibriVox",
            narrator = "",
            series = emptyList(),
            description = null,
            durationMs = 0L,
            addedAt = 1L,
            updatedAt = 1L,
            sizeBytes = 0L,
            hasCover = true,
            podcast = true,
            hasEbook = false,
            chapters = emptyList(),
        ).listed(null, null, null)

        val absEp = AbsBook(
            serverUrl = "http://abs.local:13378",
            itemId = "li_pod",
            episodeId = "ep_1",
            libraryId = "lib_1",
            title = "Chapter 1",
            author = "Alice Podcast",
            narrator = "",
            series = emptyList(),
            description = null,
            publishedAtMs = 1_700_000_000_000L,
            durationMs = 15 * 60_000L,
            addedAt = 1L,
            updatedAt = 1L,
            sizeBytes = 5_000_000L,
            hasCover = true,
            podcast = false,
            hasEbook = false,
            chapters = emptyList(),
        ).listed(null, null, AbsDownload.Done(listOf(AbsDownloadedPart("/tmp/ep1.mp3", 15 * 60_000L, 5_000_000L))))

        assertTrue(audibleShow.hasEpisodes)
        assertFalse(audibleShow.isEpisode)
        assertEquals("Podcast", progressNote(audibleShow, 1f))

        assertFalse(audibleEp.hasEpisodes)
        assertTrue(audibleEp.isEpisode)
        assertEquals("audible:B0SHOW1", audibleEp.parentId)

        assertTrue(absShow.hasEpisodes)
        assertFalse(absShow.isEpisode)
        assertEquals("Podcast", progressNote(absShow, 1f))

        assertFalse(absEp.hasEpisodes)
        assertTrue(absEp.isEpisode)
        assertEquals(absShow.id, absEp.parentId)

        val downloads = downloadedBooks(listOf(audibleShow, audibleEp, audibleEp, absShow, absEp))
        assertEquals(listOf(audibleEp.id, absEp.id), downloads.map { it.id })

        val shelf = io.github.hkvk.unabridged.book.Shelf(listOf(audibleShow, absShow, audibleEp))
        assertEquals(listOf(audibleEp.id), shelf.upNext("other").map { it.id })
    }
}
