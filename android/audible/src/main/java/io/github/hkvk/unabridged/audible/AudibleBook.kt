package io.github.hkvk.unabridged.audible

import io.github.hkvk.unabridged.audible.bridge.LibraryBook
import java.time.DateTimeException
import java.time.Instant
import kotlinx.serialization.Serializable

/** A book in the listener's Audible library, whether or not it is on the phone. */
@Serializable
data class AudibleBook(
    val asin: String,
    val title: String,
    val subtitle: String?,
    val authors: List<String>,
    val narrators: List<String>,
    val series: List<Series>,
    /** To the minute. The exact length comes with the chapters. */
    val lengthMs: Long,
    val coverUrl: String?,
    /** How much was heard, from 0 to 1. */
    val progress: Float,
    val finished: Boolean,
    val addedAt: Long,
    /** Audible lets it be kept for listening offline. */
    val downloadable: Boolean,
    val largeCoverUrl: String? = null,
) {
    val id: String get() = "audible:$asin"
}

/** A book's place in a series. The number is as Audible writes it: "1", "2.5". */
@Serializable
data class Series(val title: String, val number: String?)

internal fun LibraryBook.toAudibleBook() = AudibleBook(
    asin = asin,
    title = title,
    subtitle = subtitle,
    authors = authors,
    narrators = narrators,
    series = series.map { Series(it.title, it.number) },
    lengthMs = lengthMin.toLong() * 60_000,
    coverUrl = coverUrl,
    progress = (percent / 100).toFloat(),
    finished = finished,
    addedAt = added?.let(::timeOf) ?: 0,
    downloadable = downloadable,
    largeCoverUrl = largeCoverUrl,
)

/** These books with the [marks] that were made here, by ASIN. */
internal fun List<AudibleBook>.marked(marks: Map<String, Boolean>) = map { book -> marks[book.asin]?.let { book.copy(finished = it) } ?: book }

private fun timeOf(text: String): Long? = try {
    Instant.parse(text).toEpochMilli()
} catch (_: DateTimeException) {
    null
}
