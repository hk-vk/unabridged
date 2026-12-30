package io.github.hkvk.unabridged.audible

import io.github.hkvk.unabridged.audible.bridge.EpisodeCursor
import io.github.hkvk.unabridged.audible.bridge.EpisodeOrder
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
    /** When it was last marked finished or unfinished, on any device. */
    val markedAt: Long? = null,
    /** A podcast or an episode of one. */
    val podcast: Boolean = false,
    /** A podcast show whose episodes are listed and played one by one. */
    val hasEpisodes: Boolean = false,
    /** The podcast's ASIN, for an episode of one. */
    val parentAsin: String? = null,
    /** Release date (`YYYY-MM-DD`), when Audible gives one. */
    val releaseDate: String? = null,
) {
    val id: String get() = "audible:$asin"
}

/** Where the next page of an Audible podcast starts. */
data class AudibleEpisodeCursor(val page: UInt, val backwards: Boolean) {
    internal val bridge: EpisodeCursor get() = EpisodeCursor(page, backwards)
}

/** One page of an Audible podcast's episodes. */
data class AudibleEpisodePage(
    val episodes: List<AudibleBook>,
    val total: Int,
    val next: AudibleEpisodeCursor?,
)

internal fun episodeOrder(oldestFirst: Boolean): EpisodeOrder =
    if (oldestFirst) EpisodeOrder.OLDEST_FIRST else EpisodeOrder.NEWEST_FIRST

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
    markedAt = markedAtMs,
    podcast = podcast,
    hasEpisodes = hasEpisodes,
    parentAsin = parentAsin,
    releaseDate = releaseDate,
)

/** These books, with the marks in [ours] for those whose [marks] Audible may not have yet. */
internal fun List<AudibleBook>.keepingMarks(marks: Set<String>, ours: List<AudibleBook>): List<AudibleBook> {
    val made = ours.filter { it.asin in marks }.associateBy { it.asin }
    return map { book -> made[book.asin]?.let { book.copy(finished = it.finished, markedAt = it.markedAt) } ?: book }
}

/** With the progress and marks [ours] have, for when they aren't synced. A book new here hasn't been started. */
internal fun List<AudibleBook>.keepingProgress(ours: Collection<AudibleBook>): List<AudibleBook> {
    val here = ours.associateBy { it.asin }
    return map { book ->
        val own = here[book.asin]
        book.copy(progress = own?.progress ?: 0f, finished = own?.finished ?: false, markedAt = own?.markedAt)
    }
}

/** Overlays pending offline marks onto a cached library list on cold start. */
internal fun List<AudibleBook>.applyingWaitingMarks(waiting: Map<String, Boolean>): List<AudibleBook> {
    if (waiting.isEmpty()) return this
    return map { book -> waiting[book.asin]?.let { finished -> book.copy(finished = finished) } ?: book }
}

private fun timeOf(text: String): Long? = try {
    Instant.parse(text).toEpochMilli()
} catch (_: DateTimeException) {
    null
}
