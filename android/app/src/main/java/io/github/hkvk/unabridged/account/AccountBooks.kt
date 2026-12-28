package io.github.hkvk.unabridged.account

import io.github.hkvk.unabridged.audible.Audible
import io.github.hkvk.unabridged.audible.AudibleBook
import io.github.hkvk.unabridged.audible.AudibleException
import io.github.hkvk.unabridged.audible.Download
import io.github.hkvk.unabridged.book.Book
import io.github.hkvk.unabridged.book.Covers
import io.github.hkvk.unabridged.book.Listing
import io.github.hkvk.unabridged.book.Place
import io.github.hkvk.unabridged.book.Places
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.launch

private const val TRY_AGAIN_MS = 30_000L

/** The account's books, for the pages, and the downloaded ones as books the player can open. */
class AccountBooks(
    private val audible: Audible,
    private val covers: Covers,
    private val places: Places,
    scope: CoroutineScope,
) {
    private val _onPhone = MutableStateFlow<List<Book>>(emptyList())
    val onPhone: StateFlow<List<Book>> = _onPhone.asStateFlow()

    val listings: Flow<List<Listing>> =
        combine(audible.library.books, audible.downloads.all, places.all, onPhone) { books, downloads, places, onPhone ->
            val playable = onPhone.associateBy { it.id }
            books.orEmpty().map { it.listed(playable[it.id], places[it.id], downloads[it.asin]) }
        }

    init {
        scope.launch {
            combine(audible.library.books, audible.downloads.all) { books, downloads ->
                books.orEmpty().filter { downloads[it.asin] is Download.Done }
            }.distinctUntilChanged().collectLatest(::prepare)
        }
    }

    /** The chapters of a book may still have to come from Audible, so those that fail are tried again. */
    private suspend fun prepare(downloaded: List<AudibleBook>) {
        while (true) {
            val ready = downloaded.mapNotNull { onPhone.value.find { book -> book.id == it.id } ?: open(it) }
            _onPhone.value = ready
            if (ready.size == downloaded.size) return
            delay(TRY_AGAIN_MS)
        }
    }

    private suspend fun open(book: AudibleBook): Book? = try {
        val audio = audible.playable(book)
        book.playedFrom(audio, covers.keep(book.id)).also { opened ->
            book.placeInAccount(audio.lengthMs)?.let { places.startFrom(opened, it) }
        }
    } catch (_: AudibleException) {
        null
    }
}
