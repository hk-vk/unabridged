package io.github.hkvk.unabridged

import android.app.Application
import android.content.Context
import io.github.hkvk.unabridged.account.AccountBooks
import io.github.hkvk.unabridged.account.AccountWork
import io.github.hkvk.unabridged.audible.Audible
import io.github.hkvk.unabridged.audible.AudibleBook
import io.github.hkvk.unabridged.audible.Download
import io.github.hkvk.unabridged.book.Book
import io.github.hkvk.unabridged.book.Covers
import io.github.hkvk.unabridged.book.JsonFile
import io.github.hkvk.unabridged.book.Library
import io.github.hkvk.unabridged.book.Places
import io.github.hkvk.unabridged.book.Shelf
import io.github.hkvk.unabridged.book.shelf
import io.github.hkvk.unabridged.importing.AudioDocuments
import io.github.hkvk.unabridged.importing.AudioFileReader
import io.github.hkvk.unabridged.importing.Importer
import io.github.hkvk.unabridged.playback.Playback
import io.github.hkvk.unabridged.readalong.TimedTextSource
import io.github.hkvk.unabridged.sleepalert.LiveUpdateAccess
import io.github.hkvk.unabridged.sleepalert.SleepAlert
import java.io.File
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.MainScope
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.filterNotNull
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.flowOn
import kotlinx.coroutines.flow.mapNotNull
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeoutOrNull

private const val FIND_BOOK_MS = 5_000L

/** Builds the parts of the app once and hands them out. */
class UnabridgedApp : Application() {
    val scope = MainScope()
    val settings by lazy { Settings(this) }
    val audible by lazy { Audible.get(this) }
    val accountWork by lazy { AccountWork(audible, scope) }
    val covers by lazy {
        Covers(this) { id -> audible.library.books.value?.find { it.id == id }?.let { accountCover(it) } }
    }

    private val disk = Dispatchers.IO.limitedParallelism(1)
    val library by lazy { Library(JsonFile(File(filesDir, "library.json"), Library.serializer), scope, disk) }
    val places by lazy { Places(JsonFile(File(filesDir, "places.json"), Places.serializer), scope, disk) }
    val importer by lazy { Importer(AudioDocuments(this), AudioFileReader(this), covers, library, scope) }
    val accountBooks by lazy { AccountBooks(audible, covers, places, scope) }

    /** Everything the pages show. Null for the blink it takes to read the library. */
    val shelf: StateFlow<Shelf?> by lazy {
        combine(library.books, places.all, accountBooks.listings) { onPhone, places, account ->
            onPhone?.let { shelf(it, places, account) }
        }.flowOn(Dispatchers.Default).stateIn(scope, SharingStarted.Eagerly, null)
    }

    /** Everything that can be played. */
    private val books by lazy {
        combine(library.books.filterNotNull(), accountBooks.onPhone) { added, downloaded -> added + downloaded }
    }
    val playback by lazy { Playback(this, audible, covers, books, places, settings, scope) }
    val liveUpdates by lazy { LiveUpdateAccess(this) }
    val sleepAlert by lazy { SleepAlert(this, playback, settings) }

    /** Files on the phone come without text. A source that has some, such as Audible, goes here. */
    val timedText = TimedTextSource { null }

    override fun onCreate() {
        super.onCreate()
        sleepAlert.start(scope)
        scope.launch { keepContinueShortcut(this@UnabridgedApp, playback, covers) }
    }

    /** Finds a book to play. One from the account takes a moment to turn up after a start. */
    suspend fun findBook(id: String): Book? = withTimeoutOrNull(FIND_BOOK_MS) {
        books.mapNotNull { all -> all.find { it.id == id } }.first()
    }

    /** Large for a downloaded book, whose cover is kept for the player and the lock screen. */
    private suspend fun accountCover(book: AudibleBook): File? {
        val large = if (audible.downloads.all.value[book.asin] is Download.Done) audible.library.largeCover(book) else null
        return large ?: audible.library.cover(book)
    }

    /** Takes a book the listener added off the shelf. Its files stay on the phone. */
    fun remove(book: Book) {
        library.remove(book.id)
        places.forget(book.id)
        covers.delete(book.id)
    }
}

val Context.app: UnabridgedApp get() = applicationContext as UnabridgedApp
