package io.github.hkvk.unabridged.audible

import android.os.SystemClock
import java.io.File
import java.util.concurrent.ConcurrentHashMap
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext

private const val REFRESH_EVERY_MS = 60_000L

/** Hold a locally-made finished mark through lagging library() responses even after MarkSync finishes. */
private const val RECENT_MARK_HOLD_MS = 120_000L

/** The signed-in listener's books. The last list Audible sent is kept, so it opens offline. */
class AudibleLibrary internal constructor(
    private val covers: Covers,
    private val listening: Listening,
    private val scope: CoroutineScope,
) {
    private val _books = MutableStateFlow<List<AudibleBook>?>(null)
    private val _refreshing = MutableStateFlow(false)
    private val oneRefresh = Mutex()
    private val recentMarks = ConcurrentHashMap<String, Pair<Boolean, Long>>()
    private val recentlyAdded = ConcurrentHashMap<String, Pair<AudibleBook, Long>>()

    @Volatile
    private var shelf: Shelf? = null
    private var refreshedAt: Long? = null

    /** The latest added first. Null until it is known, and when signed out. */
    val books: StateFlow<List<AudibleBook>?> = _books.asStateFlow()

    val refreshing: StateFlow<Boolean> = _refreshing.asStateFlow()

    internal suspend fun open(shelf: Shelf) = withContext(Dispatchers.IO) {
        this@AudibleLibrary.shelf = shelf
        refreshedAt = null
        recentMarks.clear()
        recentlyAdded.clear()
        val waiting = listening.waitingMarks
        _books.value = shelf.library.read()?.applyingWaitingMarks(waiting)
        scope.launch {
            try {
                refresh()
            } catch (_: AudibleException) {
                // The screen asks again, and says what is wrong if it still is.
            }
        }
    }

    internal fun close() {
        shelf = null
        recentMarks.clear()
        recentlyAdded.clear()
        _books.value = null
    }

    /** Asks Audible for the list again, at most once a minute unless [force]d. */
    suspend fun refresh(force: Boolean = false): Unit = oneRefresh.withLock {
        val shelf = shelf ?: return
        listening.sendWaiting()
        val now = SystemClock.elapsedRealtime()
        if (!force && refreshedAt?.let { now - it < REFRESH_EVERY_MS } == true) return
        _refreshing.value = true
        try {
            // One that reached Audible while the list was on its way may be missing from it.
            val marks = listening.waitingMarks.keys
            val recentBefore = recentMarks.toMap()
            val fetched = bridged { shelf.account.library() }.map { it.toAudibleBook() }
            if (this.shelf !== shelf) return
            refreshedAt = now
            val wallNow = System.currentTimeMillis()
            val heldRecent = buildSet {
                for ((asin, mark) in (recentBefore + recentMarks)) {
                    val (finished, at) = mark
                    val remote = fetched.find { it.asin == asin }
                    val remoteCaughtUp = remote != null && remote.finished == finished
                    val remoteIsNewer = remote?.markedAt != null && remote.markedAt > at
                    if (remoteCaughtUp || remoteIsNewer || wallNow - at >= RECENT_MARK_HOLD_MS) {
                        recentMarks.remove(asin, mark)
                    } else {
                        add(asin)
                    }
                }
            }
            val missingRecent = buildList {
                for ((asin, entry) in recentlyAdded) {
                    val (book, at) = entry
                    if (fetched.any { it.asin == asin } || wallNow - at >= RECENT_MARK_HOLD_MS) {
                        recentlyAdded.remove(asin, entry)
                    } else {
                        add(book)
                    }
                }
            }
            val books = (missingRecent + fetched).keepingMarks(marks + listening.waitingMarks.keys + heldRecent, _books.value.orEmpty())
            _books.value = books
            withContext(Dispatchers.IO) { shelf.library.write(books) }
            listening.check(books.filter { it.progress > 0 && !it.finished }.map { it.asin })
        } finally {
            _refreshing.value = false
        }
    }

    /** Adds an Included (Plus Catalog) book directly to the library and updates the shelf immediately. */
    suspend fun add(asin: String) {
        val shelf = shelf ?: throw AudibleException(Problem.SignedOut, "nobody is signed in")
        val added = bridged { shelf.account.addToLibrary(asin) }?.toAudibleBook()
        if (added != null && this.shelf === shelf) {
            recentlyAdded[asin] = added to System.currentTimeMillis()
            _books.update { all ->
                val current = all.orEmpty()
                if (current.any { it.asin == asin }) current else listOf(added) + current
            }
            oneRefresh.withLock {
                val books = _books.value
                if (books != null && this@AudibleLibrary.shelf === shelf) withContext(Dispatchers.IO) { shelf.library.write(books) }
            }
        }
        try {
            refresh(force = true)
        } catch (error: AudibleException) {
            if (added == null) throw error
        }
    }

    /** Marks a book finished or not, here at once and on Audible when it can be reached. */
    fun setFinished(asin: String, finished: Boolean) {
        val shelf = shelf ?: return
        val now = System.currentTimeMillis()
        recentMarks[asin] = finished to now
        listening.mark(asin, finished)
        _books.update { all -> all?.map { if (it.asin == asin) it.copy(finished = finished, markedAt = now) else it } }
        scope.launch {
            oneRefresh.withLock {
                val books = _books.value
                if (books != null && this@AudibleLibrary.shelf === shelf) withContext(Dispatchers.IO) { shelf.library.write(books) }
            }
        }
    }

    /** The cover, about 500 pixels wide, or null when it can't be had now. */
    suspend fun cover(book: AudibleBook): File? = covers.file(book.asin, book.coverUrl)

    /** The cover for the player and the lock screen, over 1000 pixels wide when Audible has one. */
    suspend fun largeCover(book: AudibleBook): File? = covers.large(book.asin, book.largeCoverUrl)
}
