package io.github.hkvk.unabridged.account

import android.os.SystemClock
import io.github.hkvk.unabridged.Settings
import io.github.hkvk.unabridged.audible.Audible
import io.github.hkvk.unabridged.audible.AudibleBook
import io.github.hkvk.unabridged.audible.AudibleException
import io.github.hkvk.unabridged.audible.Download
import io.github.hkvk.unabridged.audible.Problem
import io.github.hkvk.unabridged.audible.logStream
import io.github.hkvk.unabridged.book.Book
import io.github.hkvk.unabridged.book.Covers
import io.github.hkvk.unabridged.book.Listing
import io.github.hkvk.unabridged.book.Place
import io.github.hkvk.unabridged.book.Places
import java.io.IOException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.async
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.supervisorScope

/** The account's books, for the pages, and those the player can open. */
class AccountBooks(
    private val audible: Audible,
    private val covers: Covers,
    private val places: Places,
    private val settings: Settings,
    private val scope: CoroutineScope,
) {
    private val onPhone = MutableStateFlow<List<Book>>(emptyList())

    /** Books played as they arrive. The pages don't list them as being on this phone. */
    private val streamed = MutableStateFlow<List<Book>>(emptyList())

    val playable: Flow<List<Book>> = combine(onPhone, streamed) { onPhone, streamed ->
        onPhone + streamed.filterNot { book -> onPhone.any { it.id == book.id } }
    }

    /** Lists the books at the places it is given, so a new place makes for one new list and not two. */
    val listings: Flow<(Map<String, Place>) -> List<Listing>> =
        combine(audible.library.books, audible.downloads.all, audible.listening.elsewhere, onPhone) { books, downloads, elsewhere, onPhone ->
            val playable = onPhone.associateBy { it.id };
            { places -> books.orEmpty().map { it.listed(playable[it.id], places[it.id], elsewhere[it.asin], downloads[it.asin]) } }
        }

    /** Known podcast episodes, keyed by their `Listing.id`. */
    val episodeListings: Flow<(Map<String, Place>) -> Map<String, Listing>> =
        combine(audible.library.episodes, audible.downloads.all, audible.listening.elsewhere, onPhone) { episodes, downloads, elsewhere, onPhone ->
            val playable = onPhone.associateBy { it.id };
            { places ->
                episodes.values.associate { ep ->
                    ep.id to ep.listed(playable[ep.id], places[ep.id], elsewhere[ep.asin], downloads[ep.asin])
                }
            }
        }

    init {
        scope.launch {
            combine(audible.library.books, audible.library.episodes, audible.downloads.all) { books, episodes, downloads ->
                (books.orEmpty() + episodes.values).filter { downloads[it.asin] is Download.Done }
            }.distinctUntilChanged().collectLatest(::prepare)
        }
        scope.launch {
            audible.library.books.map { it != null }.distinctUntilChanged().collectLatest { known ->
                if (known) reopenLast() else streamed.value = emptyList()
            }
        }
    }

    /** Gets a book that isn't on this phone ready to play as it arrives, from [atMs] or else where it was left. */
    suspend fun stream(book: AudibleBook, atMs: Long?): Book = supervisorScope {
        if (book.parentAsin != null) audible.library.keepEpisode(book)
        val asked = SystemClock.elapsedRealtime()
        val about = async {
            if (startsFromAccount(book)) audible.listening.look(book.asin)
            opened(book)
        }
        // Only this says why Audible won't let a book be played, so it is waited for first.
        audible.openStream(book)
        val ready = try {
            about.await()
        } catch (error: IOException) {
            val problem = if (error.isOutOfSpace()) Problem.NoSpace else Problem.Other
            throw AudibleException(problem, error.message.orEmpty())
        }
        logStream("ready for the player: ${SystemClock.elapsedRealtime() - asked} ms after the tap")
        val targetMs = atMs
            ?: if (book.finished) 0L
            else audible.listening.elsewhere.value[book.asin]?.takeIf { !it.bothMoved }?.positionMs
            ?: places.startOf(ready)
        scope.launch { audible.makeStreamReady(book, targetMs) }
        ready.also(::keepStreamed)
    }

    /** Whether the book was only heard on other devices, and exactly where isn't known yet. */
    private fun startsFromAccount(book: AudibleBook) =
        book.progress > 0 && !book.finished && places.all.value[book.id] == null && book.asin !in audible.listening.elsewhere.value

    /** The player had this book when the app closed. Its chapters are on the phone, so it needs no connection to show. */
    private suspend fun reopenLast() {
        val lastId = settings.lastBookId ?: return
        val last = audible.library.findById(lastId) ?: return
        if (audible.downloads.all.value[last.asin] is Download.Done) return
        val book = open(last)?.also(::keepStreamed) ?: return
        // The likeliest book to be played next, so most of the wait for it can be over by then.
        if (!audible.onMeteredNetwork) audible.makeStreamReady(last, places.startOf(book))
    }

    private fun keepStreamed(book: Book) = streamed.update { all -> (all.filterNot { it.id == book.id } + book).takeLast(4) }

    /** Each book can be played as soon as it is ready, as another's chapters or cover may still have to come from Audible. */
    private suspend fun prepare(downloaded: List<AudibleBook>) {
        onPhone.update { ready -> ready.filter { book -> downloaded.any { it.id == book.id } } }
        for (book in downloaded) {
            if (onPhone.value.any { it.id == book.id }) continue
            open(book)?.let { opened -> onPhone.update { it + opened } }
        }
    }

    private suspend fun open(book: AudibleBook): Book? = try {
        opened(book)
    } catch (_: AudibleException) {
        null
    } catch (_: IOException) {
        null // The phone has no room for the cover.
    }

    private suspend fun opened(book: AudibleBook): Book {
        val audio = audible.playable(book)
        val color = covers.keep(book.id) { audible.library.largeCover(book) ?: audible.library.cover(book) }
        return book.playedFrom(audio, color).also { opened ->
            book.placeInAccount(audio.lengthMs)?.let { places.startFrom(opened, it) }
        }
    }
}

private fun Throwable.isOutOfSpace(): Boolean {
    var current: Throwable? = this
    while (current != null) {
        if (current is android.system.ErrnoException && current.errno == android.system.OsConstants.ENOSPC) return true
        val msg = current.message
        if (msg != null && (msg.contains("ENOSPC", ignoreCase = true) || msg.contains("No space left", ignoreCase = true))) {
            return true
        }
        current = current.cause
    }
    return false
}
