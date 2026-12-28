package io.github.hkvk.unabridged.audible

import android.os.SystemClock
import java.io.File
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import kotlinx.serialization.builtins.ListSerializer
import io.github.hkvk.unabridged.audible.bridge.Account as BridgeAccount

private const val REFRESH_EVERY_MS = 60_000L

/** The signed-in listener's books. The last list Audible sent is kept, so it opens offline. */
class AudibleLibrary internal constructor(private val files: File, private val scope: CoroutineScope) {
    private class Shelf(val account: BridgeAccount, val saved: SavedJson<List<AudibleBook>>) {
        var refreshedAt: Long? = null
    }

    private val _books = MutableStateFlow<List<AudibleBook>?>(null)
    private val _refreshing = MutableStateFlow(false)
    private val covers = Covers(File(files, "covers"))
    private val oneRefresh = Mutex()

    @Volatile
    private var shelf: Shelf? = null

    /** The latest added first. Null until it is known, and when signed out. */
    val books: StateFlow<List<AudibleBook>?> = _books.asStateFlow()

    val refreshing: StateFlow<Boolean> = _refreshing.asStateFlow()

    internal suspend fun open(account: BridgeAccount) = withContext(Dispatchers.IO) {
        val saved = SavedJson(File(files, "${account.key()}/library.json"), ListSerializer(AudibleBook.serializer()))
        shelf = Shelf(account, saved)
        _books.value = saved.read()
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
        if (!force && shelf.refreshedAt?.let { now - it < REFRESH_EVERY_MS } == true) return
        _refreshing.value = true
        try {
            val books = bridged { shelf.account.library() }.map { it.toAudibleBook() }
            shelf.refreshedAt = now
            withContext(Dispatchers.IO) { shelf.saved.write(books) }
            if (this.shelf === shelf) _books.value = books
        } finally {
            _refreshing.value = false
        }
    }

    /** The cover, about 500 pixels wide, or null when it can't be had now. */
    suspend fun cover(book: AudibleBook): File? = covers.file(book)
}
