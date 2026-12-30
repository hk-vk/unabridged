package io.github.hkvk.unabridged.audible

import kotlinx.serialization.Serializable
import io.github.hkvk.unabridged.audible.bridge.BookDetails as BridgeDetails
import io.github.hkvk.unabridged.audible.bridge.Explore as BridgeExplore

/** What a book's own page says, whether or not the listener owns it. */
@Serializable
data class BookDetails(
    val asin: String,
    val title: String,
    val subtitle: String?,
    val authors: List<String>,
    val narrators: List<String>,
    val series: List<Series>,
    /** To the minute, or null when Audible doesn't say. */
    val lengthMs: Long?,
    val coverUrl: String?,
    val largeCoverUrl: String?,
    /** What it is about, in paragraphs. */
    val summary: List<String> = emptyList(),
    /** When it came out, or will: "2026-02-09". */
    val releaseDate: String? = null,
    val publisher: String? = null,
    /** As Audible names it. [languageLabel] makes it readable. */
    val language: String? = null,
    /** [Catalogue.companionPdf] can get a PDF for it. Only known of the listener's own books. */
    val hasPdf: Boolean = false,
    /** A regular audiobook, rather than a podcast, show or periodical. */
    val audiobook: Boolean = true,
    /** A podcast or an episode of one. */
    val podcast: Boolean = false,
    /** A podcast show whose episodes are listed and played one by one. */
    val hasEpisodes: Boolean = false,
    /** Included with Audible Plus or offered free (no credit needed). */
    val included: Boolean = false,
    /** Offered free on Audible (e.g. Free Tier podcasts). */
    val free: Boolean = false,
)

/** Audible's front page for this listener. No book is in it twice. */
@Serializable
data class Explore(
    /** One at a time at the top. In stores without picks it is the latest release. */
    val picks: List<Pick>,
    val newReleases: List<BookDetails>,
    val popular: List<BookDetails>,
    val bestSellers: List<BookDetails>,
    val genres: List<Genre>,
    /** The store's main language, which New releases starts with. */
    val language: String,
)

/** A book picked for the listener, and why, in the store's words. */
@Serializable
data class Pick(val reason: String, val book: BookDetails)

@Serializable
data class Genre(val id: String, val name: String)

enum class ReleaseOrder {
    /** Best sellers of the last four weeks. */
    Popular,

    /** The latest first. */
    Newest,
}

/** "mandarin_chinese" as "Mandarin chinese". */
fun languageLabel(language: String): String = language.replace('_', ' ').replaceFirstChar(Char::uppercase)

/** The languages of [books], most books first, with the [chosen] one always among them. */
fun languagesOf(books: List<BookDetails>, chosen: String?): List<String> {
    val counts = books.mapNotNull { it.language }.groupingBy { it }.eachCount()
    val all = if (chosen == null) counts else mapOf(chosen to 0) + counts
    return all.entries.sortedWith(compareByDescending<Map.Entry<String, Int>> { it.value }.thenBy { it.key }).map { it.key }
}

/** What the library already says of a book, for when Audible can't be asked for the rest. */
internal fun AudibleBook.details() =
    BookDetails(
        asin, title, subtitle, authors, narrators, series,
        lengthMs.takeIf { it > 0 }, coverUrl, largeCoverUrl,
        audiobook = !podcast,
        podcast = podcast,
        hasEpisodes = hasEpisodes,
    )

internal fun BridgeDetails.toDetails() = BookDetails(
    asin = asin,
    title = title,
    subtitle = subtitle,
    authors = authors,
    narrators = narrators,
    series = series.map { Series(it.title, it.number) },
    lengthMs = lengthMin?.let { it.toLong() * 60_000 },
    coverUrl = coverUrl,
    largeCoverUrl = largeCoverUrl,
    summary = summary,
    releaseDate = releaseDate,
    publisher = publisher,
    language = language,
    hasPdf = hasPdf,
    audiobook = audiobook,
    podcast = podcast,
    hasEpisodes = hasEpisodes,
    included = included,
    free = free,
)

internal fun BridgeExplore.toExplore() = Explore(
    picks = picks.map { Pick(it.reason, it.book.toDetails()) },
    newReleases = newReleases.map { it.toDetails() },
    popular = popular.map { it.toDetails() },
    bestSellers = bestSellers.map { it.toDetails() },
    genres = genres.map { Genre(it.id, it.name) },
    language = language,
)
