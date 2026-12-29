package io.github.hkvk.unabridged.book

import kotlin.math.abs
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer

/** Closer together than this, two bookmarks are the same moment. */
private const val SAME_MOMENT_MS = 1_000L

/** A moment kept from a book. */
@Serializable
data class Bookmark(val bookId: String, val positionMs: Long, val chapter: String, val addedAt: Long)

/** The moments the listener kept, on this phone, newest first. */
class Bookmarks(
    private val file: JsonFile<List<Bookmark>>,
    private val scope: CoroutineScope,
    private val disk: CoroutineDispatcher,
    private val now: () -> Long = System::currentTimeMillis,
) {
    private val _all = MutableStateFlow(file.read().orEmpty())
    val all: StateFlow<List<Bookmark>> = _all.asStateFlow()

    fun add(book: Book, positionMs: Long) =
        put(Bookmark(book.id, positionMs, book.chapters[book.chapterIndexAt(positionMs)].title, now()))

    /** Adds a bookmark, or brings back a removed one. */
    fun put(bookmark: Bookmark) = change { all ->
        if (all.any { it.bookId == bookmark.bookId && abs(it.positionMs - bookmark.positionMs) < SAME_MOMENT_MS }) all
        else (all + bookmark).sortedByDescending { it.addedAt }
    }

    fun remove(bookmark: Bookmark) = change { it - bookmark }

    fun forget(bookId: String) = change { all -> all.filterNot { it.bookId == bookId } }

    private fun change(edit: (List<Bookmark>) -> List<Bookmark>) {
        _all.update(edit)
        scope.launch(disk) { file.write(_all.value) }
    }

    companion object {
        val serializer = ListSerializer(Bookmark.serializer())
    }
}
