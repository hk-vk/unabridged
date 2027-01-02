package io.github.hkvk.unabridged.readinglog

import io.github.hkvk.unabridged.audible.AudibleBook
import io.github.hkvk.unabridged.audible.bridge.HeardBook
import io.github.hkvk.unabridged.audible.bridge.ShelfBook
import io.github.hkvk.unabridged.audiobookshelf.AbsBook
import io.github.hkvk.unabridged.book.Listing
import io.github.hkvk.unabridged.playback.NowPlaying
import java.time.Instant
import java.time.ZoneId
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.map

/** How often the log hears where a playing book is. Trackers hear of it far less often. */
private const val HEAR_EVERY_MS = 30_000L

/**
 * Tells the reading log where the listener is while a book plays, and once more when they stop. Only listening counts,
 * so a book that is merely open, or whose place came from another device, says nothing.
 */
suspend fun logListening(now: Flow<NowPlaying?>, positionMs: () -> Long, hear: (NowPlaying, positionMs: Long, settled: Boolean) -> Unit) {
    var heard: Pair<NowPlaying, Long>? = null
    // The chapter and such change without telling anything new.
    now.map { it?.copy(chapterIndex = 0, loading = false, problem = null) }.distinctUntilChanged().collectLatest { now ->
        // The player is at another book by now, so the last place heard is all there is of this one.
        heard?.takeIf { (before, _) -> before.book.id != now?.book?.id }?.let { (before, place) -> hear(before, place, true) }
        if (now == null || !now.playing) {
            if (now != null && heard?.first?.book?.id == now.book.id) hear(now, positionMs(), true)
            heard = null
            return@collectLatest
        }
        while (true) {
            val place = positionMs()
            heard = now to place
            hear(now, place, false)
            delay(HEAR_EVERY_MS)
        }
    }
}

/** What helps a tracker to know a book, or null for a podcast, which they don't have. */
fun heardBook(id: String, title: String, author: String, lengthMs: Long, audible: AudibleBook?, abs: AbsBook?): HeardBook? {
    if (audible?.podcast == true || audible?.parentAsin != null || abs?.podcast == true || abs?.episodeId != null) return null
    return HeardBook(
        id = id,
        title = title,
        author = author,
        isbn = abs?.isbn?.takeIf(String::isNotBlank),
        asin = audible?.asin ?: abs?.catalogAsin?.takeIf(String::isNotBlank),
        lengthMs = lengthMs.coerceAtLeast(0).toULong(),
    )
}

/** The books the listener started or finished, for the list that Goodreads and StoryGraph import. */
fun shelfBooks(books: List<Listing>, zone: ZoneId = ZoneId.systemDefault()): List<ShelfBook> = books
    .filter { !it.hasEpisodes && !it.isEpisode && (it.finished || it.inProgress) }
    .map { book ->
        val at = book.place?.updatedAt?.takeIf { it > 0 }
        ShelfBook(
            title = book.title,
            author = book.author,
            isbn = book.absBook?.isbn,
            finished = book.finished,
            day = at?.let { Instant.ofEpochMilli(it).atZone(zone).toLocalDate().toString() },
        )
    }
