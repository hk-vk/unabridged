package io.github.hkvk.unabridged.importing

import android.net.Uri
import io.github.hkvk.unabridged.book.Book
import io.github.hkvk.unabridged.book.Covers
import io.github.hkvk.unabridged.book.Library
import java.io.IOException
import java.util.concurrent.ExecutionException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

sealed interface ImportState {
    data object Idle : ImportState
    data class Reading(val done: Int, val total: Int) : ImportState

    /** Something the listener should know, such as files that couldn't be read. */
    data class Notice(val text: String) : ImportState
}

/** Adds picked files to the library. */
class Importer(
    private val documents: AudioDocuments,
    private val reader: AudioFileReader,
    private val covers: Covers,
    private val library: Library,
    private val scope: CoroutineScope,
) {
    private val _state = MutableStateFlow<ImportState>(ImportState.Idle)
    val state: StateFlow<ImportState> = _state.asStateFlow()

    fun addFiles(uris: List<Uri>) = start { documents.picked(uris) }

    fun addFolder(tree: Uri) = start { documents.inFolder(tree) }

    private val _maybeOne = MutableStateFlow<List<MaybeOne>>(emptyList())

    /** Books just added that may be one, to ask the listener about. */
    val maybeOne: StateFlow<List<MaybeOne>> = _maybeOne.asStateFlow()

    /** The listener has been asked. */
    fun asked(maybe: MaybeOne) {
        _maybeOne.value -= maybe
    }

    /** Makes them one book. [forget] is told about each that is gone. */
    fun combine(maybe: MaybeOne, forget: (String) -> Unit) {
        scope.launch {
            val book = withContext(Dispatchers.IO) { toBook(combined(maybe)) }
            library.add(listOf(book))
            maybe.bookIds.forEach(forget)
        }
    }

    fun dismissNotice() {
        if (_state.value is ImportState.Notice) _state.value = ImportState.Idle
    }

    private fun start(find: () -> List<AudioDocument>) {
        if (_state.value is ImportState.Reading) return
        _state.value = ImportState.Reading(0, 0)
        scope.launch {
            _state.value = try {
                withContext(Dispatchers.IO) { import(find()) }
            } catch (_: SecurityException) {
                ImportState.Notice("Android didn't allow reading those files. Try picking them again.")
            }
        }
    }

    private suspend fun import(all: List<AudioDocument>): ImportState {
        val (lists, others) = all.partition { it.mayListChapters }
        val skipped = others.mapNotNull { file -> file.skip?.let { file.name to it } }.toMutableList()
        val found = others.filter { it.skip == null }
        val files = found.mapIndexedNotNull { i, document ->
            _state.value = ImportState.Reading(i, found.size)
            try {
                reader.read(document)
            } catch (_: IOException) {
                null.also { skipped += document.name to Skip.Damaged }
            } catch (_: ExecutionException) {
                null.also { skipped += document.name to Skip.Damaged }
            }
        }
        val books = draftBooks(files) { folder -> chapterFiles(lists.filter { it.folder == folder }) }
        // Someone who added them before has already said they are separate.
        val known = library.loaded().mapTo(HashSet()) { it.id }
        library.add(books.map(::toBook))
        _maybeOne.value += maybeOne(files, books).filter { maybe -> maybe.bookIds.none(known::contains) }
        val note = skippedInWords(skipped, anyAdded = files.isNotEmpty())
        return when {
            note != null -> ImportState.Notice(note)
            files.isEmpty() -> ImportState.Notice("No audio files there.")
            else -> ImportState.Idle
        }
    }

    /** Read one by one, as the first often does. */
    private fun chapterFiles(lists: List<AudioDocument>): Sequence<ChapterFile> =
        lists.sortedBy { it.name }.asSequence().mapNotNull { list -> documents.text(list)?.let { ChapterFile(list.name, it) } }

    private fun toBook(draft: BookDraft): Book {
        val color = covers.save(draft.id, draft.artwork, draft.title, draft.author)
        return Book(
            id = draft.id,
            title = draft.title,
            author = draft.author.ifEmpty { "Unknown author" },
            narrator = draft.narrator,
            parts = draft.parts,
            chapters = draft.chapters,
            coverColor = color,
            addedAt = System.currentTimeMillis(),
        )
    }
}
