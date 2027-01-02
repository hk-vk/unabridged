package io.github.hkvk.unabridged.book

import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.MapSerializer
import kotlinx.serialization.builtins.serializer

@Serializable
data class Place(val positionMs: Long, val updatedAt: Long, val finished: Boolean = false)

/** Where the listener is in each book, on this phone. */
class Places(
    private val file: JsonFile<Map<String, Place>>,
    private val scope: CoroutineScope,
    private val disk: CoroutineDispatcher,
    private val now: () -> Long = System::currentTimeMillis,
) {
    private val _all = MutableStateFlow(file.read().orEmpty())
    val all: StateFlow<Map<String, Place>> = _all.asStateFlow()

    /** Where to start playing: the saved place, or the beginning of a finished book. */
    fun startOf(book: Book): Long {
        val place = _all.value[book.id] ?: return 0
        return if (place.finished) 0 else place.positionMs.coerceIn(0, book.durationMs)
    }

    fun save(book: Book, positionMs: Long) =
        put(book.id, Place(positionMs.coerceIn(0, book.durationMs), now()))

    fun finish(id: String, lengthMs: Long) = put(id, Place(lengthMs, now(), finished = true))

    /** Takes a book back to its beginning, as if it was never started. */
    fun startOver(id: String) = put(id, Place(0, now()))

    /** Begins a book at a [place] reached somewhere else, unless it was played here. */
    fun startFrom(book: Book, place: Place) {
        if ((_all.value[book.id]?.updatedAt ?: 0L) == 0L) put(book.id, place)
    }

    /** Puts back the place a book had [before] it was marked finished. */
    fun restore(id: String, before: Place?) = if (before == null) forget(id) else put(id, before)

    fun forget(id: String) = change { it - id }

    private fun put(id: String, place: Place) = change { it + (id to place) }

    private fun change(edit: (Map<String, Place>) -> Map<String, Place>) {
        _all.update(edit)
        scope.launch(disk) { file.write(_all.value) }
    }

    companion object {
        val serializer = MapSerializer(String.serializer(), Place.serializer())
    }
}
