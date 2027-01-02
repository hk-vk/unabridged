package io.github.hkvk.unabridged.book

import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.serialization.Serializable

/** Books the listener took off Continue listening, and ones hidden from the library, by their ids. */
@Serializable
data class SetAside(val removed: Set<String> = emptySet(), val hidden: Set<String> = emptySet()) {
    /** Whether [book] is hidden. A podcast takes its episodes with it. */
    fun hides(book: Listing): Boolean = book.id in hidden || book.parentId in hidden
}

/** What the listener set aside, on this phone only. The books keep their place. */
class SetAsideBooks(
    private val file: JsonFile<SetAside>,
    private val scope: CoroutineScope,
    private val disk: CoroutineDispatcher,
) {
    private val _all = MutableStateFlow(file.read() ?: SetAside())
    val all: StateFlow<SetAside> = _all.asStateFlow()

    /** Takes a book off Continue listening until it is played again. */
    fun remove(id: String) = change { it.copy(removed = it.removed + id) }

    fun bringBack(id: String) = change { it.copy(removed = it.removed - id) }

    fun hide(ids: Collection<String>) = change { it.copy(hidden = it.hidden + ids) }

    fun showAgain(ids: Collection<String>) = change { it.copy(hidden = it.hidden - ids) }

    fun forget(id: String) = change { SetAside(it.removed - id, it.hidden - id) }

    private fun change(edit: (SetAside) -> SetAside) {
        val before = _all.value
        _all.update(edit)
        // Every book that starts playing comes through here.
        if (_all.value != before) scope.launch(disk) { file.write(_all.value) }
    }
}
