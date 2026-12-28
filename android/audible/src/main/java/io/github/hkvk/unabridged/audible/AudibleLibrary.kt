package io.github.hkvk.unabridged.audible

import android.os.SystemClock
import java.io.File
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

/** The signed-in listener's books. The last list Audible sent is kept, so it opens offline. */
class AudibleLibrary internal constructor(
    private val covers: Covers,
    private val listening: Listening,
    private val scope: CoroutineScope,
) {
    private val _books = MutableStateFlow<List<AudibleBook>?>(null)
    private val _refreshing = MutableStateFlow(false)
    private val oneRefresh = Mutex()

    @Volatile
    private var shelf: Shelf? = null
    private var refreshedAt: Long? = null

    /** The latest added first. Null until it is known, and when signed out. */
    val books: StateFlow<List<AudibleBook>?> = _books.asStateFlow()

    val refreshing: StateFlow<Boolean> = _refreshing.asStateFlow()

    internal suspend fun open(shelf: Shelf) = withContext(Dispatchers.IO) {
        this@AudibleLibrary.shelf = shelf
        refreshedAt = null
        _books.value = shelf.library.read()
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
        _books.value = null
    }

    /** Asks Audible for the list again, at most once a minute unless [force]d. */
    suspend fun refresh(force: Boolean = false): Unit = oneRefresh.withLock {
        val shelf = shelf ?: return
        val now = SystemClock.elapsedRealtime()
        if (!force && refreshedAt?.let { now - it < REFRESH_EVERY_MS } == true) return
        _refreshing.value = true
        try {
            // One that reached Audible while the list was on its way may be missing from it.
            val marks = listening.waitingMarks.keys
            val fetched = bridged { shelf.account.library() }.map { it.toAudibleBook() }
            if (this.shelf !== shelf) return
            refreshedAt = now
            val books = fetched.keepingMarks(marks + listening.waitingMarks.keys, _books.value.orEmpty())
            _books.value = books
            withContext(Dispatchers.IO) { shelf.library.write(books) }
            listening.check(books.filter { it.progress > 0 && !it.finished }.map { it.asin })
        } finally {
            _refreshing.value = false
        }
    }

    /** Marks a book finished or not, here at once and on Audible when it can be reached. */
    fun setFinished(asin: String, finished: Boolean) {
        val shelf = shelf ?: return
        listening.mark(asin, finished)
        val now = System.currentTimeMillis()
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
