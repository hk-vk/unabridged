package io.github.hkvk.unabridged.states

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import io.github.hkvk.unabridged.audible.AudibleBook
import io.github.hkvk.unabridged.audible.BookDetails
import io.github.hkvk.unabridged.audible.Download
import io.github.hkvk.unabridged.audible.Problem
import io.github.hkvk.unabridged.audible.Series
import io.github.hkvk.unabridged.book.AudioPart
import io.github.hkvk.unabridged.book.Book
import io.github.hkvk.unabridged.book.Chapter
import io.github.hkvk.unabridged.book.Listing
import io.github.hkvk.unabridged.book.Place
import io.github.hkvk.unabridged.ui.bookpage.BookMoment
import io.github.hkvk.unabridged.ui.bookpage.BookPageActions
import io.github.hkvk.unabridged.ui.bookpage.BookPageContent
import io.github.hkvk.unabridged.ui.bookpage.Missing
import io.github.hkvk.unabridged.ui.bookpage.pageBook
import io.github.hkvk.unabridged.ui.pages.PageEdges

/** A book's own page, with a made-up book. */
val bookPageStates: Map<String, @Composable () -> Unit> = mapOf(
    "book" to { OnPage(inAccount.copy(place = halfway)) },
    "book-on-phone" to { OnPage(inAccount.copy(place = halfway, book = audio)) },
    "book-playing" to { OnPage(inAccount.copy(place = halfway, book = audio), playing = true) },
    "book-getting-ready" to { OnPage(inAccount, gettingReady = true) },
    "book-not-started" to { OnPage(inAccount) },
    "book-downloading" to { OnPage(inAccount.copy(place = halfway, download = Download.Running(0.62f))) },
    "book-paused" to { OnPage(inAccount.copy(download = Download.Paused(0.4f, null))) },
    "book-finished" to { OnPage(inAccount.copy(place = Place(LENGTH, DAY, finished = true), book = audio)) },
    "book-offline" to { OnPage(inAccount.copy(place = halfway), known = false, missing = Missing.NotFetched(null), online = false) },
    "book-loading" to { OnPage(inAccount, known = false, missing = Missing.OnItsWay) },
    "book-problem" to { OnPage(inAccount, known = false, missing = Missing.NotFetched(Problem.Busy)) },
    "book-not-yours" to { OnPage(null) },
    "book-own-file" to { OnPage(inAccount.copy(audible = null, place = halfway, book = audio), known = false) },
)

private const val HOUR = 3_600_000L
private const val LENGTH = 11 * HOUR + 240_000L
private const val DAY = 1_765_540_000_000L
private const val ID = "made-up-0"

private val halfway = Place(LENGTH * 44 / 100, updatedAt = 1)

private val audio = Book(
    ID, "Long Winter Light", "Mara Ellison", "Tom Avery", listOf(AudioPart("none", LENGTH)),
    listOf("First Snow", "The Ridge Road", "Snowline", "Nine Days of Oil", "Beacons", "The Upper Station", "Thaw")
        .mapIndexed { i, title -> Chapter(title, LENGTH / 7 * i, LENGTH / 7) },
    coverColor = 0, addedAt = 0,
)

private val inAccount = Listing(
    ID, audio.title, audio.author, audio.narrator, LENGTH, addedAt = 0, place = null, book = null,
    audible = AudibleBook("made-up", audio.title, null, listOf(audio.author), listOf(audio.narrator), emptyList(), LENGTH, null, 0f, false, 0, true),
)

private val details = BookDetails(
    "made-up", audio.title, "A novel of the high stations", listOf(audio.author), listOf(audio.narrator),
    listOf(Series("The High Stations", "1")), LENGTH, null, null,
    listOf(
        "When the last supply sledge fails to reach the upper station, Ines Marrow has nine days of lamp oil and a radio that only listens. " +
            "Below her, the valley believes the station has been empty for years. Above her, someone has started lighting the old beacons.",
        "Told over a single winter, this is a story about the people who keep watch, and about what they owe to those who have forgotten they are there.",
    ),
    "2025-11-04", "Fennel House Audio",
)

@Composable
private fun OnPage(
    listing: Listing?,
    known: Boolean = true,
    missing: Missing? = null,
    online: Boolean = true,
    playing: Boolean = false,
    gettingReady: Boolean = false,
) = Box(Modifier.fillMaxSize()) {
    val book = pageBook(ID, listing, details.takeIf { known }, listing?.book?.chapters.orEmpty()) ?: return@Box
    BookPageContent(book, BookMoment(playing, gettingReady, online, 1f), missing, PageEdges(48f, 48f), BookPageActions({}, {}, {}, {}, {}, {}, {}, {}, {}))
}
