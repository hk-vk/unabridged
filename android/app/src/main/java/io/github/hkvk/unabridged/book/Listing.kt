package io.github.hkvk.unabridged.book

import androidx.compose.runtime.Immutable
import io.github.hkvk.unabridged.audible.AudibleBook
import io.github.hkvk.unabridged.audible.Download
import io.github.hkvk.unabridged.audible.Series
import io.github.hkvk.unabridged.audiobookshelf.AbsBook
import io.github.hkvk.unabridged.audiobookshelf.AbsDownload

/** Where a book comes from, used by the Home/Library switcher and filters. */
enum class BookSource {
    Audible,
    Audiobookshelf,
    Local,
}

/**
 * A book as the pages list it, whether or not its audio is on this phone. One
 * from an account has no [book] until it has been downloaded.
 */
@Immutable
data class Listing(
    val id: String,
    val title: String,
    val author: String,
    val narrator: String,
    val lengthMs: Long,
    val addedAt: Long,
    /** Null for a book that hasn't been started. */
    val place: Place?,
    val book: Book?,
    /** The same book in the listener's Audible account, for those that come from there. */
    val audible: AudibleBook? = null,
    val download: Download? = null,
    /** The same book on the listener's Audiobookshelf server, for those that come from there. */
    val absBook: AbsBook? = null,
    val absDownload: AbsDownload? = null,
    /** For a podcast, whether any of its episodes has been downloaded. */
    val hasEpisodeOnPhone: Boolean = false,
) {
    val source: BookSource
        get() = when {
            audible != null -> BookSource.Audible
            absBook != null -> BookSource.Audiobookshelf
            else -> BookSource.Local
        }

    val series: List<Series>
        get() = audible?.series ?: absBook?.series?.map { Series(it.name, it.sequence) }.orEmpty()

    val finished: Boolean get() = place?.finished == true
    val inProgress: Boolean get() = positionMs > 0

    /** Whether this book's audio is stored locally on this phone (either a local file or a finished download). A podcast is once an episode is. */
    val onPhone: Boolean
        get() = book != null || download is Download.Done || absDownload is AbsDownload.Done || hasEpisodeOnPhone

    /** Whether this remote (Audible or Audiobookshelf) book has been downloaded to this phone. */
    val isDownloaded: Boolean
        get() = source != BookSource.Local && onPhone

    /** Whether this is a podcast show whose episodes are opened and played one by one. */
    val hasEpisodes: Boolean
        get() = audible?.hasEpisodes == true || absBook?.podcast == true

    /** Whether this is an individual episode of a podcast. */
    val isEpisode: Boolean
        get() = audible?.parentAsin != null || absBook?.episodeId != null

    /** The owning podcast's ID, when this is an episode. */
    val parentId: String?
        get() = audible?.parentAsin?.let { "audible:$it" } ?: absBook?.parentId

    /** Release date (`YYYY-MM-DD`) for Audible episodes, if known. */
    val releaseDate: String?
        get() = audible?.releaseDate

    /** Release timestamp (epoch ms) for Audiobookshelf episodes, if known. */
    val publishedAtMs: Long
        get() = absBook?.publishedAtMs ?: 0L

    /** How far into the book the listener is. A finished book starts over. */
    val positionMs: Long get() = place?.takeUnless { it.finished }?.positionMs ?: 0

    val chapters: List<Chapter>
        get() = book?.chapters
            ?: absBook?.let { abs ->
                io.github.hkvk.unabridged.account.absChaptersOrParts(
                    abs.chapters,
                    title,
                    lengthMs,
                    splitLong = abs.episodeId == null,
                )
            }
            ?: listOf(Chapter(title, 0, lengthMs))
}

fun Book.listed(place: Place?) = Listing(id, title, author, narrator, durationMs, addedAt, place, this)
