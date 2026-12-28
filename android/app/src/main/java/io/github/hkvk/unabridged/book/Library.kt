package io.github.hkvk.unabridged.book

import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.filterNotNull
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.serialization.builtins.ListSerializer

/**
 * Every book the listener has, newest first. The screens and the player only
 * know [Book], so another source, such as Audible, joins by adding its books here.
 */
class Library(
    private val file: JsonFile<List<Book>>,
    private val scope: CoroutineScope,
    /** Runs one write at a time, so an older list never lands on a newer one. */
    private val disk: CoroutineDispatcher,
) {
    private val _books = MutableStateFlow<List<Book>?>(null)

    /** Null until the list has been read. */
    val books: StateFlow<List<Book>?> = _books.asStateFlow()

    init {
        scope.launch(disk) { _books.value = file.read().orEmpty() }
    }

    suspend fun loaded(): List<Book> = books.filterNotNull().first()

    suspend fun find(id: String): Book? = loaded().find { it.id == id }

    /** Adds books, replacing any that are already here so their files are found again. */
    suspend fun add(added: List<Book>) {
        loaded()
        val ids = added.mapTo(HashSet()) { it.id }
        change { books -> added + books.filterNot { it.id in ids } }
    }

    fun remove(id: String) = change { books -> books.filterNot { it.id == id } }

    private fun change(edit: (List<Book>) -> List<Book>) {
        _books.update { edit(it.orEmpty()) }
        scope.launch(disk) { file.write(_books.value.orEmpty()) }
    }

    companion object {
        val serializer = ListSerializer(Book.serializer())
    }
}
