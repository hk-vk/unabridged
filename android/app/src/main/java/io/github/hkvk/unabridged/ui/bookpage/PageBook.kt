package io.github.hkvk.unabridged.ui.bookpage

import androidx.compose.runtime.Immutable
import io.github.hkvk.unabridged.account.inWords
import io.github.hkvk.unabridged.audible.BookDetails
import io.github.hkvk.unabridged.audible.Download
import io.github.hkvk.unabridged.audiobookshelf.AbsDownload
import io.github.hkvk.unabridged.book.BookSource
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
        PageBook(
            id,
            listing.title,
            details?.subtitle ?: listing.audible?.subtitle ?: listing.absBook?.subtitle,
            listing.author,
            listing.narrator,
            listing,
            details,
            chapters,
        )
    details != null ->
        PageBook(id, details.title, details.subtitle, details.authors.joinToString(", "), details.narrators.joinToString(", "), null, details)
    else -> null
}

/** Description paragraphs from Audible [BookDetails] or Audiobookshelf metadata (stripping HTML tags). */
fun summaryParagraphsOf(book: PageBook): List<String> {
    val audible = book.details?.summary
    if (!audible.isNullOrEmpty()) return audible
    val raw = book.listing?.absBook?.let { it.descriptionPlain?.takeIf(String::isNotBlank) ?: it.description }
        ?: return emptyList()
    return htmlToParagraphs(raw)
}

private fun htmlToParagraphs(raw: String): List<String> {
    val cleaned = raw
        .replace(Regex("(?i)<br\\s*/?>"), "\n")
        .replace(Regex("(?i)</p>\\s*<p[^>]*>"), "\n\n")
        .replace(Regex("<[^>]+>"), "")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&nbsp;", " ")
    return cleaned.split(Regex("\\n\\s*\\n+"))
        .map { it.trim().replace(Regex("[ \\t]+"), " ") }
        .filter { it.isNotEmpty() }
}

fun playLabel(book: Listing): String = when {
    book.finished -> "Listen again"
    book.inProgress -> "Resume"
    else -> "Play"
}

/** Where the listener is, and anything that stands in the way of playing. Null when there is nothing to say. */
fun whereWords(book: Listing, speed: Float, online: Boolean): String? {
    val here = book.book != null
    val download = book.download
    val absDownload = book.absDownload
    return when {
        !here && download != null -> comingWords(download, online)
        !here && absDownload != null -> absComingWords(absDownload, online)
        book.finished -> finishedWords(book)
        book.inProgress -> {
            val left = "${percent(book.positionMs, book.lengthMs)}, ${timeLeft(book.positionMs, book.lengthMs, speed)}"
            if (here || online) left else "$left. It needs a connection to play."
        }
        here -> null
        !online -> "It needs a connection to play."
        book.audible?.downloadable == false -> "Audible doesn’t let this one be downloaded."
        else -> null
    }
}

private fun absComingWords(download: AbsDownload, online: Boolean): String = when (download) {
    is AbsDownload.Waiting -> if (online) "Waiting to download" else "Downloads once you have a connection."
    is AbsDownload.Running -> {
        val pct = if (download.totalBytes > 0) ((download.downloadedBytes * 100) / download.totalBytes).toInt().coerceIn(0, 100) else 0
        "Downloading, $pct%"
    }
    is AbsDownload.Paused -> if (download.fraction > 0f) "Download paused at ${(download.fraction * 100).toInt()}%." else "Download paused."
    is AbsDownload.Done -> "Getting it ready"
    is AbsDownload.Failed -> download.message
}

private fun comingWords(download: Download, online: Boolean): String = when (download) {
    is Download.Waiting -> if (online) "Waiting to download" else "Downloads once you have a connection."
    is Download.Running -> "Downloading, ${(download.fraction * 100).toInt()}%"
    is Download.Preparing, is Download.Done -> "Getting it ready"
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

const val SERIES = "Series"

/** What there is to know about a book, by name. */
fun factsOf(book: PageBook): List<Pair<String, String>> = buildList {
    (book.listing?.lengthMs ?: book.details?.lengthMs)?.takeIf { it > 0 }?.let { add("Length" to spokenTime(it)) }
    book.listing?.let { listing ->
        val from = when (listing.source) {
            BookSource.Audible -> "Audible"
            BookSource.Audiobookshelf -> "Audiobookshelf"
            BookSource.Local -> "Your files"
        }
        add("From" to from)
    }
    val details = book.details
    if (details != null) {
        details.series.firstOrNull()?.let { series -> add(SERIES to (series.number?.let { "${series.title}, book $it" } ?: series.title)) }
        details.releaseDate?.let { add("Released" to dayOf(it)) }
        details.publisher?.let { add("Publisher" to it) }
        return@buildList
    }
    book.listing?.series?.firstOrNull()?.let { series ->
        add(SERIES to (series.number?.let { "${series.title}, book $it" } ?: series.title))
    }
    book.listing?.absBook?.let { abs ->
        (abs.publishedDate ?: abs.publishedYear)?.takeIf(String::isNotBlank)?.let { add("Released" to dayOf(it)) }
        abs.publisher?.takeIf(String::isNotBlank)?.let { add("Publisher" to it) }
        abs.language?.takeIf(String::isNotBlank)?.let { lang ->
            add("Language" to lang.trim().replaceFirstChar { it.titlecase(Locale.ENGLISH) })
        }
        if (abs.genres.isNotEmpty()) add("Genres" to abs.genres.joinToString(", "))
        if (abs.tags.isNotEmpty()) add("Tags" to abs.tags.joinToString(", "))
        val audioParts = buildList {
            abs.audioFormat?.takeIf(String::isNotBlank)?.let { add(it.uppercase(Locale.ENGLISH)) }
            abs.audioCodec?.takeIf(String::isNotBlank)?.let { codec ->
                val up = codec.uppercase(Locale.ENGLISH)
                if (none { it.equals(up, ignoreCase = true) }) add(up)
            }
            abs.audioBitRate?.takeIf { it > 0 }?.let { add("${it / 1000} kbps") }
            abs.numAudioFiles?.takeIf { it > 1 }?.let { add("$it files") }
        }
        if (audioParts.isNotEmpty()) add("Audio" to audioParts.joinToString(" · "))
        if (abs.sizeBytes > 0L) add("Size" to formatBytes(abs.sizeBytes))
        val edition = buildList {
            when (abs.abridged) {
                true -> add("Abridged")
                false -> add("Unabridged")
                null -> Unit
            }
            if (abs.explicit == true) add("Explicit")
        }
        if (edition.isNotEmpty()) add("Edition" to edition.joinToString(" · "))
        if (abs.hasEbook) {
            add("Ebook" to (abs.ebookFormat?.takeIf(String::isNotBlank)?.let { "Included (${it.uppercase(Locale.ENGLISH)})" } ?: "Included"))
        }
        abs.isbn?.takeIf(String::isNotBlank)?.let { add("ISBN" to it) }
        abs.catalogAsin?.takeIf(String::isNotBlank)?.let { add("ASIN" to it) }
    }
}

private fun formatBytes(bytes: Long): String = when {
    bytes >= 1_000_000_000L -> String.format(Locale.ENGLISH, "%.2f GB", bytes / 1_000_000_000.0)
    bytes >= 1_000_000L -> String.format(Locale.ENGLISH, "%.1f MB", bytes / 1_000_000.0)
    else -> String.format(Locale.ENGLISH, "%.0f KB", bytes / 1_000.0)
}

private val dayAndMonth = DateTimeFormatter.ofPattern("d MMMM", Locale.ENGLISH)
private val fullDate = DateTimeFormatter.ofPattern("d MMMM yyyy", Locale.ENGLISH)

/** "2025-11-04" as "4 November 2025". */
private fun dayOf(date: String): String = try {
    LocalDate.parse(date).format(fullDate)
} catch (_: DateTimeParseException) {
    date
}
