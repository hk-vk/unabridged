package io.github.hkvk.unabridged.account

import io.github.hkvk.unabridged.audible.Elsewhere
import io.github.hkvk.unabridged.audiobookshelf.AbsBook
import io.github.hkvk.unabridged.audiobookshelf.AbsDownload
import io.github.hkvk.unabridged.audiobookshelf.AbsManager
import io.github.hkvk.unabridged.audiobookshelf.absBookId
import io.github.hkvk.unabridged.audiobookshelf.parseAbsId
import io.github.hkvk.unabridged.book.Book
import io.github.hkvk.unabridged.book.Covers
import io.github.hkvk.unabridged.book.Listing
import io.github.hkvk.unabridged.book.Place
import io.github.hkvk.unabridged.book.Places
import java.util.concurrent.ConcurrentHashMap
import kotlin.math.abs
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.async
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

private const val SAME_PLACE_MS = 30_000L

/**
 * Manages Audiobookshelf books on the shelf: downloaded playable books,
 * active streaming books, cover caching, two-device position reconciliation,
 * and playback session syncing.
 */
class AbsBooks(
    private val abs: AbsManager,
    private val covers: Covers,
    private val places: Places,
    private val scope: CoroutineScope,
) {
    private data class OpenSession(
        val sessionId: String,
        val durationMs: Long,
        var lastPositionMs: Long,
        var lastSyncAtMs: Long,
    )

    private val onPhone = MutableStateFlow<List<Book>>(emptyList())
    private val streamed = MutableStateFlow<List<Book>>(emptyList())
    private val activeSessions = ConcurrentHashMap<String, OpenSession>()

    private val _elsewhere = MutableStateFlow<Map<String, Elsewhere>>(emptyMap())
    val elsewhere: StateFlow<Map<String, Elsewhere>> = _elsewhere.asStateFlow()

    val playable: Flow<List<Book>> = combine(onPhone, streamed) { local, remote ->
        local + remote.filterNot { book -> local.any { it.id == book.id } }
    }

    val listings: Flow<(Map<String, Place>) -> List<Listing>> =
        combine(abs.books, abs.downloads, onPhone) { books, downloads, local ->
            val playableById = local.associateBy { it.id };
            { places ->
                books.orEmpty().map { item ->
                    item.listed(playableById[item.id], places[item.id], downloads[item.downloadKey])
                }
            }
        }

    /** Known podcast episodes, keyed by their `Listing.id`. */
    val episodeListings: Flow<(Map<String, Place>) -> Map<String, Listing>> =
        combine(abs.episodes, abs.downloads, onPhone) { episodes, downloads, local ->
            val playableById = local.associateBy { it.id };
            { places ->
                episodes.mapValues { (_, ep) ->
                    ep.listed(playableById[ep.id], places[ep.id], downloads[ep.downloadKey])
                }
            }
        }

    init {
        // Clear active streams, sessions, and conflicts immediately on Audiobookshelf sign-out
        // so Playback.follow(books) stops playback cleanly just like Audible sign-out.
        scope.launch {
            abs.account.collect { account ->
                if (account is io.github.hkvk.unabridged.audiobookshelf.AbsAccount.SignedOut) {
                    activeSessions.clear()
                    streamed.value = emptyList()
                    onPhone.value = emptyList()
                    _elsewhere.value = emptyMap()
                }
            }
        }
        scope.launch {
            combine(abs.books, abs.episodes, abs.downloads) { books, episodes, downloads ->
                (books.orEmpty() + episodes.values).mapNotNull { book ->
                    val done = downloads[book.downloadKey] as? AbsDownload.Done ?: return@mapNotNull null
                    book to done.parts
                }
            }.distinctUntilChanged { old, new ->
                old.size == new.size && old.zip(new).all { (a, b) ->
                    a.first.id == b.first.id &&
                        a.first.title == b.first.title &&
                        a.first.chapters == b.first.chapters &&
                        a.second == b.second
                }
            }.collectLatest(::prepareDownloaded)
        }
    }

    /** Seeds local place from known server progress on first open and respects remote finished state. */
    fun seedPlaceOnOpen(book: Book): Long? {
        val ref = parseAbsId(book.id) ?: return null
        val here = places.all.value[book.id]
        val absBook = abs.find(ref.itemId, ref.episodeId)
        // The session starts at the server's place, which may be someone else's.
        val sessionPos = if (!abs.isSyncing) 0L else activeSessions[ref.downloadKey]?.lastPositionMs ?: 0L
        val remotePos = maxOf(absBook?.positionMs ?: 0L, sessionPos)
        val remoteUpdated = absBook?.progressUpdatedAt ?: 0L
        if (absBook?.finished == true) {
            val listeningAgain = here != null && !here.finished && remoteUpdated > 0L && here.updatedAt > remoteUpdated
            if (!listeningAgain) {
                if (here?.finished != true) places.finish(book.id, book.durationMs)
                return 0L
            }
        }
        if ((here == null || here.updatedAt == 0L) && remotePos > 0L && here?.finished != true) {
            places.startFrom(book, Place(remotePos, remoteUpdated))
            return remotePos.coerceIn(0L, book.durationMs)
        }
        return null
    }

    /** Pushes a periodic (30s) or paused-seek position save to Audiobookshelf so progress never lags. */
    fun saveProgress(bookId: String, positionMs: Long, durationMs: Long) {
        val ref = parseAbsId(bookId) ?: return
        val session = activeSessions[ref.downloadKey]
        if (session != null) {
            val now = System.currentTimeMillis()
            val elapsed = ((now - session.lastSyncAtMs).coerceAtLeast(0L) / 1000L).coerceAtMost(300L)
            val prevPos = session.lastPositionMs
            session.lastPositionMs = positionMs
            session.lastSyncAtMs = now
            abs.syncSession(
                itemId = ref.itemId,
                episodeId = ref.episodeId,
                sessionId = session.sessionId,
                currentTimeMs = positionMs,
                startTimeMs = prevPos,
                timeListenedSecs = elapsed,
                durationMs = durationMs,
                startedAtMs = now - elapsed * 1000L,
                onSessionExpired = { activeSessions.remove(ref.downloadKey) },
            )
        } else {
            abs.setProgress(ref.itemId, ref.episodeId, positionMs, durationMs)
        }
    }

    /** Starts a streaming session for [book] (or podcast episode) and returns a playable [Book]. */
    suspend fun stream(book: AbsBook): Book {
        // Close any previous open session for this book/episode before opening a fresh one.
        activeSessions.remove(book.downloadKey)?.let { prev ->
            val elapsed = ((System.currentTimeMillis() - prev.lastSyncAtMs).coerceAtLeast(0L) / 1000L).coerceAtMost(3600L)
            abs.closeSession(prev.sessionId, prev.lastPositionMs, elapsed, prev.durationMs)
        }
        val (session, color) = coroutineScope {
            val sessionDeferred = async { abs.startPlay(book.itemId, book.episodeId) }
            val colorDeferred = async { covers.keep(book.id) { abs.coverFile(book.itemId) } }
            sessionDeferred.await() to colorDeferred.await()
        }
        val totalMs = maxOf(session.durationMs.toLong(), book.durationMs)
        activeSessions[book.downloadKey] = OpenSession(
            sessionId = session.sessionId,
            durationMs = totalMs,
            lastPositionMs = session.currentTimeMs.toLong(),
            lastSyncAtMs = System.currentTimeMillis(),
        )
        return book.playedFromStream(session, color).also { ready ->
            streamed.update { all ->
                val next = all.filterNot { it.id == ready.id } + ready
                if (next.size > 4) {
                    next.dropLast(4).forEach { evicted ->
                        parseAbsId(evicted.id)?.downloadKey?.let { key ->
                            activeSessions.remove(key)?.let { old ->
                                abs.closeSession(old.sessionId, old.lastPositionMs, 0L, old.durationMs)
                            }
                        }
                    }
                }
                next.takeLast(4)
            }
        }
    }

    /** Checks the server's current progress for [bookId] and flags a conflict if another device moved. */
    fun checkRemote(bookId: String) {
        if (!abs.isSyncing) return
        val ref = parseAbsId(bookId) ?: return
        scope.launch {
            val remote = abs.itemProgress(ref.itemId, ref.episodeId) ?: return@launch
            val remotePos = remote.positionMs.toLong()
            if (!abs.isSyncing) return@launch
            if (remotePos <= 0L) return@launch
            val here = places.all.value[bookId]
            val herePos = here?.positionMs ?: 0L
            if (abs(remotePos - herePos) > SAME_PLACE_MS && remote.updatedAtMs > (here?.updatedAt ?: 0L)) {
                val bothMoved = here != null && here.updatedAt > 0L && herePos > 0L
                _elsewhere.update {
                    it + (bookId to Elsewhere(remotePos, remote.updatedAtMs.takeIf { ts -> ts > 0L }, bothMoved))
                }
            }
        }
    }

    /** When sync was last turned on. What was heard before isn't the server's to count. */
    @Volatile
    private var syncingSince = 0L

    /** Counts listening from now, after sync was turned on. */
    fun restartListeningTime() {
        syncingSince = System.currentTimeMillis()
        activeSessions.values.forEach { it.lastSyncAtMs = syncingSince }
    }

    /** Sync was turned off: there is no other device to follow or ask about. */
    fun forgetElsewhere() {
        _elsewhere.value = emptyMap()
    }

    /** Returns another device's place for [bookId] if it can be followed automatically (only remote moved), clearing it. */
    fun follow(bookId: String): Elsewhere? {
        val found = _elsewhere.value[bookId] ?: return null
        if (found.bothMoved) return null
        _elsewhere.update { it - bookId }
        return found
    }

    /** Listener chose to jump to another device's place for [bookId]. */
    fun goThere(bookId: String): Elsewhere? {
        val found = _elsewhere.value[bookId] ?: return null
        _elsewhere.update { it - bookId }
        return found
    }

    /** Listener chose to stay at [positionMs] and push it to Audiobookshelf. */
    fun stay(bookId: String, positionMs: Long, durationMs: Long) {
        _elsewhere.update { it - bookId }
        val ref = parseAbsId(bookId) ?: return
        abs.setProgress(ref.itemId, ref.episodeId, positionMs, durationMs)
    }

    /** Reports listening progress for an `abs:` book or episode using real wall-clock listening seconds. */
    fun recordListening(
        bookId: String,
        startAtMs: Long,
        endAtMs: Long,
        startPositionMs: Long,
        endPositionMs: Long,
        durationMs: Long,
        @Suppress("UNUSED_PARAMETER") speed: Float,
    ) {
        val ref = parseAbsId(bookId) ?: return
        // Audiobookshelf expects real wall-clock seconds listened, not speed-multiplied audio seconds.
        val listenedSecs = ((endAtMs - maxOf(startAtMs, syncingSince)).coerceAtLeast(0L) / 1000L)
        if (listenedSecs <= 0L && endPositionMs == startPositionMs) return
        val session = activeSessions[ref.downloadKey]
        if (session != null) {
            session.lastPositionMs = endPositionMs
            session.lastSyncAtMs = endAtMs
            abs.syncSession(
                itemId = ref.itemId,
                episodeId = ref.episodeId,
                sessionId = session.sessionId,
                currentTimeMs = endPositionMs,
                startTimeMs = startPositionMs,
                timeListenedSecs = listenedSecs,
                durationMs = durationMs,
                startedAtMs = startAtMs,
                onSessionExpired = { activeSessions.remove(ref.downloadKey) },
            )
        } else {
            abs.recordOfflineListening(
                itemId = ref.itemId,
                episodeId = ref.episodeId,
                durationMs = durationMs,
                startTimeMs = startPositionMs,
                currentTimeMs = endPositionMs,
                timeListenedSecs = listenedSecs,
                startedAtMs = startAtMs,
            )
        }
    }

    /** Closes any active streaming session for [bookId] with final position and elapsed time. */
    fun closeSession(bookId: String, positionMs: Long, durationMs: Long) {
        val ref = parseAbsId(bookId) ?: return
        val session = activeSessions.remove(ref.downloadKey) ?: return
        val elapsed = ((System.currentTimeMillis() - session.lastSyncAtMs).coerceAtLeast(0L) / 1000L).coerceAtMost(3600L)
        abs.closeSession(
            session.sessionId,
            positionMs,
            elapsed,
            durationMs.coerceAtLeast(session.durationMs),
            itemId = ref.itemId,
            episodeId = ref.episodeId,
        )
    }

    /** Marks an `abs:` book or episode finished or unfinished on the server. */
    fun setFinished(bookId: String, positionMs: Long, durationMs: Long, finished: Boolean) {
        val ref = parseAbsId(bookId) ?: return
        _elsewhere.update { it - bookId }
        abs.setFinished(ref.itemId, ref.episodeId, positionMs, durationMs, finished)
    }

    /** Syncs server bookmarks into local storage when ABS refreshes. */
    fun mergeBookmarksInto(bookmarks: io.github.hkvk.unabridged.book.Bookmarks) {
        scope.launch {
            combine(abs.account, abs.bookmarks, abs.books) { account, remoteByItem, books ->
                val connected = account as? io.github.hkvk.unabridged.audiobookshelf.AbsAccount.Connected ?: return@combine emptyList()
                val booksByItem = books.orEmpty().associateBy { it.itemId }
                remoteByItem.flatMap { (itemId, list) ->
                    val bookId = absBookId(connected.serverUrl, itemId)
                    val book = booksByItem[itemId]
                    list.map { bm ->
                        val posMs = bm.timeMs.toLong()
                        val chapterTitle = bm.title.ifBlank {
                            book?.chapters?.lastOrNull { it.startMs.toLong() <= posMs }?.title ?: "Bookmark"
                        }
                        io.github.hkvk.unabridged.book.Bookmark(
                            bookId = bookId,
                            positionMs = posMs,
                            chapter = chapterTitle,
                            addedAt = bm.createdAtMs.takeIf { it > 0L } ?: System.currentTimeMillis(),
                        )
                    }
                }
            }.collect { remote ->
                remote.forEach(bookmarks::put)
            }
        }
    }

    private suspend fun prepareDownloaded(items: List<Pair<AbsBook, List<io.github.hkvk.unabridged.audiobookshelf.AbsDownloadedPart>>>) {
        val ids = items.mapTo(HashSet()) { it.first.id }
        val removedIds = onPhone.value.map { it.id }.filter { it !in ids }.toSet()
        onPhone.update { existing -> existing.filter { it.id in ids } }
        // Prune removed or newly-downloaded books from streamed and close any superseded streaming sessions.
        if (removedIds.isNotEmpty() || ids.isNotEmpty()) {
            streamed.update { existing -> existing.filterNot { it.id in removedIds || it.id in ids } }
            for ((book, _) in items) {
                activeSessions.remove(book.downloadKey)?.let { old ->
                    val elapsed = ((System.currentTimeMillis() - old.lastSyncAtMs).coerceAtLeast(0L) / 1000L).coerceAtMost(3600L)
                    abs.closeSession(old.sessionId, old.lastPositionMs, elapsed, old.durationMs)
                }
            }
        }
        for ((book, parts) in items) {
            val color = runCatching { covers.keep(book.id) { abs.coverFile(book.itemId) } }.getOrDefault(0xFF4A4458.toInt())
            val opened = book.playedFromParts(parts, color)
            onPhone.update { existing -> existing.filterNot { it.id == opened.id } + opened }
        }
    }
}
