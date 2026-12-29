package io.github.hkvk.unabridged.account

import io.github.hkvk.unabridged.audiobookshelf.AbsBook
import io.github.hkvk.unabridged.audiobookshelf.AbsDownload
import io.github.hkvk.unabridged.audiobookshelf.AbsManager
import io.github.hkvk.unabridged.audiobookshelf.parseAbsBookId
import io.github.hkvk.unabridged.book.Book
import io.github.hkvk.unabridged.book.Covers
import io.github.hkvk.unabridged.book.Listing
import io.github.hkvk.unabridged.book.Place
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

/**
 * Manages Audiobookshelf books on the shelf: downloaded playable books,
 * active streaming books, cover caching, and playback session syncing.
 */
class AbsBooks(
    private val abs: AbsManager,
    private val covers: Covers,
    private val scope: CoroutineScope,
) {
    private val onPhone = MutableStateFlow<List<Book>>(emptyList())
    private val streamed = MutableStateFlow<List<Book>>(emptyList())
    private val activeSessions = mutableMapOf<String, String>()

    val playable: Flow<List<Book>> = combine(onPhone, streamed) { local, remote ->
        local + remote.filterNot { book -> local.any { it.id == book.id } }
    }

    val listings: Flow<(Map<String, Place>) -> List<Listing>> =
        combine(abs.books, abs.downloads, onPhone) { books, downloads, local ->
            val playableById = local.associateBy { it.id };
            { places ->
                books.orEmpty().map { item ->
                    item.listed(playableById[item.id], places[item.id], downloads[item.itemId])
                }
            }
        }

    init {
        scope.launch {
            combine(abs.books, abs.downloads) { books, downloads ->
                books.orEmpty().mapNotNull { book ->
                    val done = downloads[book.itemId] as? AbsDownload.Done ?: return@mapNotNull null
                    book to done.parts
                }
            }.distinctUntilChanged().collectLatest(::prepareDownloaded)
        }
    }

    /** Starts a streaming session for [book] and returns a playable [Book]. */
    suspend fun stream(book: AbsBook): Book {
        val session = abs.startPlay(book.itemId)
        activeSessions[book.itemId] = session.sessionId
        val color = covers.keep(book.id) { abs.coverFile(book.itemId) }
        return book.playedFromStream(session, color).also { ready ->
            streamed.update { all -> (all.filterNot { it.id == ready.id } + ready).takeLast(4) }
        }
    }

    /** Reports listening progress for an `abs:` book, using active stream sync or offline session queue. */
    fun recordListening(
        bookId: String,
        startAtMs: Long,
        endAtMs: Long,
        startPositionMs: Long,
        endPositionMs: Long,
        durationMs: Long,
        speed: Float,
    ) {
        val (_, itemId) = parseAbsBookId(bookId) ?: return
        val listenedSecs = (((endAtMs - startAtMs).coerceAtLeast(0L) / 1000.0) * speed).toLong()
        if (listenedSecs <= 0L && endPositionMs == startPositionMs) return
        val sessionId = activeSessions[itemId]
        if (sessionId != null) {
            abs.syncSession(sessionId, endPositionMs, listenedSecs, durationMs)
        } else {
            abs.recordOfflineListening(
                itemId = itemId,
                durationMs = durationMs,
                startTimeMs = startPositionMs,
                currentTimeMs = endPositionMs,
                timeListenedSecs = listenedSecs,
                startedAtMs = startAtMs,
            )
        }
    }

    /** Closes any active streaming session for [bookId]. */
    fun closeSession(bookId: String, positionMs: Long, durationMs: Long) {
        val (_, itemId) = parseAbsBookId(bookId) ?: return
        val sessionId = activeSessions.remove(itemId) ?: return
        abs.closeSession(sessionId, positionMs, 0L, durationMs)
    }

    /** Marks an `abs:` book finished or unfinished on the server. */
    fun setFinished(bookId: String, positionMs: Long, durationMs: Long, finished: Boolean) {
        val (_, itemId) = parseAbsBookId(bookId) ?: return
        abs.setFinished(itemId, positionMs, durationMs, finished)
    }

    private suspend fun prepareDownloaded(items: List<Pair<AbsBook, List<io.github.hkvk.unabridged.audiobookshelf.AbsDownloadedPart>>>) {
        val ids = items.mapTo(HashSet()) { it.first.id }
        onPhone.update { existing -> existing.filter { it.id in ids } }
        for ((book, parts) in items) {
            if (onPhone.value.any { it.id == book.id }) continue
            val color = runCatching { covers.keep(book.id) { abs.coverFile(book.itemId) } }.getOrDefault(0xFF4A4458.toInt())
            val opened = book.playedFromParts(parts, color)
            onPhone.update { it + opened }
        }
    }
}
