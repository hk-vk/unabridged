package io.github.hkvk.unabridged.book

import io.github.hkvk.unabridged.MINUTE
import io.github.hkvk.unabridged.audible.AudibleBook
import io.github.hkvk.unabridged.audible.Download
import io.github.hkvk.unabridged.audible.Series
import io.github.hkvk.unabridged.audiobookshelf.AbsBook
import io.github.hkvk.unabridged.audiobookshelf.AbsDownload
import io.github.hkvk.unabridged.audiobookshelf.AbsDownloadedPart
import io.github.hkvk.unabridged.audiobookshelf.bridge.AbsSeries
import io.github.hkvk.unabridged.testBook
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class LibraryViewTest {
    private fun book(id: String, title: String, author: String, minutes: Int, place: Place? = null) =
        Listing(id, title, author, "", minutes * MINUTE, addedAt = 0, place, book = null)

    private fun audibleBook(
        asin: String,
        title: String,
        series: List<Series> = emptyList(),
    ) = AudibleBook(
        asin = asin,
        title = title,
        subtitle = null,
        authors = listOf("Author"),
        narrators = listOf("Narrator"),
        series = series,
        lengthMs = 60 * MINUTE,
        coverUrl = null,
        progress = 0f,
        finished = false,
        addedAt = 0,
        downloadable = true,
    )

    private fun absBook(
        id: String,
        title: String,
        podcast: Boolean = false,
        series: List<AbsSeries> = emptyList(),
    ) = AbsBook(
        serverUrl = "https://books.example.com",
        itemId = id,
        libraryId = "lib-1",
        title = title,
        author = "Author",
        narrator = "Narrator",
        series = series,
        description = null,
        durationMs = 60 * MINUTE,
        addedAt = 0,
        updatedAt = 0,
        sizeBytes = 0,
        hasCover = false,
        podcast = podcast,
        hasEbook = false,
        chapters = emptyList(),
    )

    private val books = listOf(
        book("1", "The Martian", "Andy Weir", 650, Place(0, updatedAt = 10, finished = true)),
        book("2", "A Wizard of Earthsea", "Ursula K. Le Guin, Someone Else", 440),
        book("3", "dune", "Frank Herbert", 1260, Place(MINUTE, updatedAt = 20)),
        book("4", "Old Notes", "", 5, Place(0, updatedAt = 5)),
        testBook.listed(null).copy(id = "5", title = "Zebra", author = "Zed"),
    )

    private fun order(sort: Sort) = LibraryView(sort).of(books).joinToString("") { it.id }
    private fun kept(filter: Filter) = LibraryView(filter = filter).of(books).joinToString("") { it.id }

    @Test
    fun `each order puts books where a listener looks`() {
        assertEquals("12345", order(Sort.Added))
        assertEquals("31425", order(Sort.Listened))
        assertEquals("31425", order(Sort.Title))
        assertEquals("23154", order(Sort.Author))
        assertEquals("31254", order(Sort.Length))
    }

    @Test
    fun `filters keep the books they name`() {
        assertEquals("12345", kept(Filter.All))
        assertEquals("3", kept(Filter.InProgress))
        assertEquals("1", kept(Filter.Finished))
        // A book taken back to its beginning counts as not started.
        assertEquals("245", kept(Filter.NotStarted))
        assertEquals("2345", kept(Filter.Unfinished))
        assertEquals("5", kept(Filter.OnThisPhone))
        assertEquals("12345", kept(Filter.YourFiles))
    }

    @Test
    fun `downloaded filter keeps only downloaded remote books including finished downloads`() {
        val audibleCloud = audibleBook("B1", "Cloud Book")
        val audibleReady = audibleBook("B2", "Ready Book")
        val audibleDonePendingOpen = audibleBook("B3", "Just Downloaded")
        val absDone = absBook("li-done", "ABS Downloaded")
        val local = testBook.listed(null).copy(id = "local-1", title = "Local File")

        val mixed = listOf(
            Listing(audibleCloud.id, audibleCloud.title, "A", "", 60 * MINUTE, 0, null, book = null, audible = audibleCloud),
            Listing(audibleReady.id, audibleReady.title, "A", "", 60 * MINUTE, 0, null, book = testBook.copy(id = audibleReady.id), audible = audibleReady, download = Download.Done(1000)),
            Listing(audibleDonePendingOpen.id, audibleDonePendingOpen.title, "A", "", 60 * MINUTE, 0, null, book = null, audible = audibleDonePendingOpen, download = Download.Done(2000)),
            Listing(absDone.id, absDone.title, "A", "", 60 * MINUTE, 0, null, book = null, absBook = absDone, absDownload = AbsDownload.Done(listOf(AbsDownloadedPart("/tmp/a.m4b", 60 * MINUTE, 3000L)))),
            local,
        )

        assertFalse(mixed[0].isDownloaded)
        assertTrue(mixed[1].isDownloaded)
        assertTrue(mixed[2].isDownloaded)
        assertTrue(mixed[3].isDownloaded)
        assertFalse(mixed[4].isDownloaded)

        assertEquals(
            listOf(audibleReady.id, audibleDonePendingOpen.id, absDone.id),
            LibraryView(filter = Filter.Downloaded).of(mixed).map { it.id },
        )
        assertEquals(
            listOf(audibleReady.id, audibleDonePendingOpen.id, absDone.id, local.id),
            LibraryView(filter = Filter.OnThisPhone).of(mixed).map { it.id },
        )
    }

    @Test
    fun `a podcast counts as downloaded once one of its episodes is`() {
        fun AbsBook.onShelf(download: AbsDownload? = null) =
            Listing(id, title, author, "", 60 * MINUTE, 0, null, book = null, absBook = this, absDownload = download)

        val kept = absBook("li-kept", "Kept Show", podcast = true)
        val other = absBook("li-other", "Other Show", podcast = true)
        val done = AbsDownload.Done(listOf(AbsDownloadedPart("/tmp/e.mp3", 60 * MINUTE, 3000L)))
        val shelf = Shelf(listOf(kept.onShelf(), other.onShelf())).withEpisodes(
            listOf(
                kept.copy(episodeId = "e1", podcast = false).onShelf(done),
                kept.copy(episodeId = "e2", podcast = false).onShelf(),
                other.copy(episodeId = "e3", podcast = false).onShelf(),
            ),
        )

        assertEquals(listOf(kept.id), LibraryView(filter = Filter.Downloaded).of(shelf.books).map { it.id })
        assertEquals(listOf(kept.id), LibraryView(filter = Filter.OnThisPhone).of(shelf.books).map { it.id })
        assertEquals(listOf(other.id), LibraryView(filter = Filter.NotDownloaded).of(shelf.books).map { it.id })
    }

    @Test
    fun `series sort groups books by series in numeric book order and puts standalones last`() {
        val exp10 = audibleBook("E10", "Tiamat's Wrath", listOf(Series("The Expanse", "8")))
        val exp1 = audibleBook("E1", "Leviathan Wakes", listOf(Series("The Expanse", "1")))
        val exp2 = audibleBook("E2", "Caliban's War", listOf(Series("the expanse", "2")))
        val expNovella = audibleBook("E25", "Gods of Risk", listOf(Series("The Expanse", "2.5")))
        val expUnnumbered = audibleBook("E99", "Memory's Legion", listOf(Series("The Expanse", null)))
        val dune1 = absBook("D1", "Dune", series = listOf(AbsSeries("Dune", "Book 1")))
        val standalone = audibleBook("S1", "Project Hail Mary")

        val mixed = listOf(
            Listing(standalone.id, standalone.title, "Andy Weir", "", 60 * MINUTE, 0, null, null, audible = standalone),
            Listing(exp10.id, exp10.title, "James S. A. Corey", "", 60 * MINUTE, 0, null, null, audible = exp10),
            Listing(expUnnumbered.id, expUnnumbered.title, "James S. A. Corey", "", 60 * MINUTE, 0, null, null, audible = expUnnumbered),
            Listing(exp2.id, exp2.title, "James S. A. Corey", "", 60 * MINUTE, 0, null, null, audible = exp2),
            Listing(dune1.id, dune1.title, "Frank Herbert", "", 60 * MINUTE, 0, null, null, absBook = dune1),
            Listing(expNovella.id, expNovella.title, "James S. A. Corey", "", 60 * MINUTE, 0, null, null, audible = expNovella),
            Listing(exp1.id, exp1.title, "James S. A. Corey", "", 60 * MINUTE, 0, null, null, audible = exp1),
        )

        val sections = LibraryView(Sort.Series).sections(mixed)
        assertEquals(listOf("Dune", "The Expanse", STANDALONE_SECTION), sections.map { it.title })
        assertEquals(listOf(dune1.id), sections[0].books.map { it.id })
        assertEquals(
            listOf(exp1.id, exp2.id, expNovella.id, exp10.id, expUnnumbered.id),
            sections[1].books.map { it.id },
        )
        assertEquals(listOf(standalone.id), sections[2].books.map { it.id })

        // Flat Sort.Series ordering matches section order.
        assertEquals(
            sections.flatMap { it.books }.map { it.id },
            LibraryView(Sort.Series).of(mixed).map { it.id },
        )

        // A series can have that name too.
        val namesake = audibleBook("N1", "Alone", listOf(Series("Standalone", "1")))
        val both = LibraryView(Sort.Series).sections(
            mixed + Listing(namesake.id, namesake.title, "Someone", "", 60 * MINUTE, 0, null, null, audible = namesake),
        ).filter { it.title == STANDALONE_SECTION }
        assertEquals(listOf(true, false), both.map { it.isSeries })

        // When no books belong to a series, no redundant Standalone heading is produced.
        val noSeriesSections = LibraryView(Sort.Series).sections(books)
        assertEquals(1, noSeriesSections.size)
        assertEquals(null, noSeriesSections[0].title)
    }

    @Test
    fun `audiobookshelf books are excluded from your files and filtered by source`() {
        val absItem = absBook("li-1", "Server Book")
        val absPodcast = absBook("li-2", "Server Podcast", podcast = true)
        val local = book("local", "Phone Book", "Someone", 30)
        val mixed = listOf(
            local,
            Listing(absItem.id, absItem.title, absItem.author, absItem.narrator, absItem.durationMs, 0, null, null, absBook = absItem),
            Listing(absPodcast.id, absPodcast.title, absPodcast.author, absPodcast.narrator, absPodcast.durationMs, 0, null, null, absBook = absPodcast),
        )
        assertEquals(listOf("local"), LibraryView(filter = Filter.YourFiles).of(mixed).map { it.id })
        assertEquals(listOf(absPodcast.id), LibraryView(filter = Filter.Podcasts).of(mixed).map { it.id })
        assertEquals(2, Shelf(mixed).fromSource(BookSource.Audiobookshelf).books.size)
        assertEquals(1, Shelf(mixed).fromSource(BookSource.Local).books.size)
        assertEquals(3, Shelf(mixed).fromSource(null).books.size)
    }

    @Test
    fun `combining orthogonal filters intersects them and conflicting filters swap cleanly`() {
        val cloudUnstarted = audibleBook("C1", "Cloud Unstarted")
        val cloudInProgress = audibleBook("C2", "Cloud In Progress")
        val downloadedUnstarted = audibleBook("D1", "Downloaded Unstarted")
        val downloadedFinished = audibleBook("D2", "Downloaded Finished")
        val localUnstarted = testBook.listed(null).copy(id = "local-unstarted", title = "Local Unstarted")

        val mixed = listOf(
            Listing(cloudUnstarted.id, cloudUnstarted.title, "A", "", 60 * MINUTE, 0, null, book = null, audible = cloudUnstarted),
            Listing(cloudInProgress.id, cloudInProgress.title, "A", "", 60 * MINUTE, 0, Place(10 * MINUTE, updatedAt = 1), book = null, audible = cloudInProgress),
            Listing(downloadedUnstarted.id, downloadedUnstarted.title, "A", "", 60 * MINUTE, 0, null, book = testBook.copy(id = downloadedUnstarted.id), audible = downloadedUnstarted, download = Download.Done(1000)),
            Listing(downloadedFinished.id, downloadedFinished.title, "A", "", 60 * MINUTE, 0, Place(60 * MINUTE, updatedAt = 2, finished = true), book = testBook.copy(id = downloadedFinished.id), audible = downloadedFinished, download = Download.Done(1000)),
            localUnstarted,
        )

        // HAR-150 example 1: On this phone + Not started
        val onPhoneNotStarted = LibraryView().toggle(Filter.OnThisPhone).toggle(Filter.NotStarted)
        assertEquals(listOf(Filter.NotStarted, Filter.OnThisPhone), onPhoneNotStarted.activeFilters)
        assertEquals(
            listOf(downloadedUnstarted.id, localUnstarted.id),
            onPhoneNotStarted.of(mixed).map { it.id },
        )

        // HAR-150 example 2: Not downloaded + Not started (swaps OnThisPhone -> NotDownloaded)
        val notDownloadedNotStarted = onPhoneNotStarted.toggle(Filter.NotDownloaded)
        assertEquals(listOf(Filter.NotStarted, Filter.NotDownloaded), notDownloadedNotStarted.activeFilters)
        assertEquals(
            listOf(cloudUnstarted.id),
            notDownloadedNotStarted.of(mixed).map { it.id },
        )

        // Toggling a progress filter swaps within Progress without dropping NotDownloaded
        val notDownloadedInProgress = notDownloadedNotStarted.toggle(Filter.InProgress)
        assertEquals(listOf(Filter.InProgress, Filter.NotDownloaded), notDownloadedInProgress.activeFilters)
        assertEquals(
            listOf(cloudInProgress.id),
            notDownloadedInProgress.of(mixed).map { it.id },
        )

        // Unfinished is a progress filter too, and brings both back with NotDownloaded
        val notDownloadedUnfinished = notDownloadedInProgress.toggle(Filter.Unfinished)
        assertEquals(listOf(Filter.Unfinished, Filter.NotDownloaded), notDownloadedUnfinished.activeFilters)
        assertEquals(listOf(cloudUnstarted.id, cloudInProgress.id), notDownloadedUnfinished.of(mixed).map { it.id })
        assertEquals(listOf(Filter.Finished, Filter.NotDownloaded), notDownloadedUnfinished.toggle(Filter.Finished).activeFilters)

        // Toggling an active filter turns it off; clearFilters resets to unfiltered
        assertEquals(listOf(Filter.NotDownloaded), notDownloadedInProgress.toggle(Filter.InProgress).activeFilters)
        assertFalse(notDownloadedInProgress.clearFilters().isFiltered)
    }

    @Test
    fun `filters saved by this and older versions still load`() {
        assertEquals(setOf(Filter.Unfinished, Filter.Downloaded), savedFilters("Unfinished,Downloaded", null))
        assertEquals(setOf(Filter.NotStarted, Filter.OnThisPhone), savedFilters("NotStarted,OnThisPhone", null))
        // One that was cleared stays cleared, whatever an older version left behind.
        assertEquals(emptySet<Filter>(), savedFilters("", "Finished"))
        // Before filters could be combined, a single one was saved.
        assertEquals(setOf(Filter.YourFiles), savedFilters(null, "YourFiles"))
        assertEquals(emptySet<Filter>(), savedFilters(null, "All"))
        assertEquals(emptySet<Filter>(), savedFilters(null, null))
        // A newer version's filter is passed over.
        assertEquals(setOf(Filter.Podcasts), savedFilters("Podcasts,SomethingNew", null))
    }
}
