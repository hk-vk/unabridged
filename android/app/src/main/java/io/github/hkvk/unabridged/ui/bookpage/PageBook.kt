package io.github.hkvk.unabridged.ui.bookpage

import androidx.compose.runtime.Immutable
import io.github.hkvk.unabridged.account.inWords
import io.github.hkvk.unabridged.audible.BookDetails
import io.github.hkvk.unabridged.audible.Download
import io.github.hkvk.unabridged.book.Chapter
import io.github.hkvk.unabridged.book.Listing
import io.github.hkvk.unabridged.book.percent
import io.github.hkvk.unabridged.book.spokenTime
import io.github.hkvk.unabridged.book.timeLeft
import java.time.Instant
import java.time.LocalDate
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.time.format.DateTimeParseException
import java.util.Locale

/** A book as its page shows it: from the listener's [listing], Audible's [details], or both. */
@Immutable
data class PageBook(
    val id: String,
    val title: String,
    val subtitle: String?,
    val author: String,
    val narrator: String,
    /** Null for a book the listener doesn't have. */
    val listing: Listing?,
    val details: BookDetails?,
    /** Empty until they are known. */
    val chapters: List<Chapter> = emptyList(),
)

/** Null when nothing is known of the book. */
fun pageBook(id: String, listing: Listing?, details: BookDetails?, chapters: List<Chapter>): PageBook? = when {
    listing != null ->
        PageBook(id, listing.title, details?.subtitle ?: listing.audible?.subtitle, listing.author, listing.narrator, listing, details, chapters)
    details != null ->
        PageBook(id, details.title, details.subtitle, details.authors.joinToString(", "), details.narrators.joinToString(", "), null, details)
    else -> null
}

fun playLabel(book: Listing): String = when {
    book.finished -> "Listen again"
    book.inProgress -> "Resume"
    else -> "Play"
}

/** Where the listener is, and where the book is. */
fun whereWords(book: Listing, speed: Float, online: Boolean): String {
    val here = book.book != null
    val download = book.download
    return when {
        !here && download != null -> comingWords(download, online)
        book.finished -> finishedWords(book) + if (here) " On this phone." else " Not on this phone."
        book.inProgress -> {
            val left = "${percent(book.positionMs, book.lengthMs)}, ${timeLeft(book.positionMs, book.lengthMs, speed)}"
            if (here || online) left else "$left. It needs a connection to play."
        }
        here -> if (book.audible == null) "From your own files." else "On this phone."
        !online -> "Not on this phone. It needs a connection to play."
        book.audible?.downloadable == false -> "Plays over your connection. Audible doesn’t let this one be downloaded."
        else -> "Not on this phone. Plays over your connection."
    }
}

private fun comingWords(download: Download, online: Boolean): String = when (download) {
    is Download.Waiting -> if (online) "Waiting to download. You can listen meanwhile." else "Downloads once you have a connection."
    is Download.Running -> "Downloading, ${(download.fraction * 100).toInt()}%. You can listen meanwhile."
    is Download.Preparing, is Download.Done -> "Downloaded. Getting it ready."
    is Download.Paused -> download.problem?.inWords() ?: "Download paused at ${(download.fraction * 100).toInt()}%."
}

private fun finishedWords(book: Listing): String {
    val at = book.place?.updatedAt?.takeIf { it > 0 } ?: return "Finished."
    val day = Instant.ofEpochMilli(at).atZone(ZoneId.systemDefault()).toLocalDate()
    return "Finished on ${day.format(if (day.year == LocalDate.now().year) dayAndMonth else fullDate)}."
}

/** The chapter the listener is in, or -1 when they aren't in one. */
fun PageBook.currentChapter(): Int =
    if (listing?.inProgress == true) chapters.indexOfLast { it.startMs <= listing.positionMs } else -1

private const val SHORT_LIST = 3

/** The few chapters around the [current] one, or all of them. */
fun chaptersShown(count: Int, current: Int, all: Boolean): IntRange {
    if (all || count <= SHORT_LIST) return 0 until count
    val first = (current - 1).coerceIn(0, count - SHORT_LIST)
    return first until first + SHORT_LIST
}

/** What there is to know about a book, by name. */
fun factsOf(book: PageBook): List<Pair<String, String>> = buildList {
    (book.listing?.lengthMs ?: book.details?.lengthMs)?.takeIf { it > 0 }?.let { add("Length" to spokenTime(it)) }
    val details = book.details ?: return@buildList
    details.series.firstOrNull()?.let { series -> add("Series" to (series.number?.let { "${series.title}, book $it" } ?: series.title)) }
    details.releaseDate?.let { add("Released" to dayOf(it)) }
    details.publisher?.let { add("Publisher" to it) }
}

private val dayAndMonth = DateTimeFormatter.ofPattern("d MMMM", Locale.ENGLISH)
private val fullDate = DateTimeFormatter.ofPattern("d MMMM yyyy", Locale.ENGLISH)

/** "2025-11-04" as "4 November 2025". */
private fun dayOf(date: String): String = try {
    LocalDate.parse(date).format(fullDate)
} catch (_: DateTimeParseException) {
    date
}
