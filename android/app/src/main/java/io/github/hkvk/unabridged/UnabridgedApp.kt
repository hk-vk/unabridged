package io.github.hkvk.unabridged

import android.app.Application
import android.content.Context
import io.github.hkvk.unabridged.account.AccountBooks
import io.github.hkvk.unabridged.account.AccountPlaces
import io.github.hkvk.unabridged.account.AccountWork
import io.github.hkvk.unabridged.account.DownloadChoices
import io.github.hkvk.unabridged.account.HeardAgain
import io.github.hkvk.unabridged.account.StoreBooks
import io.github.hkvk.unabridged.account.asinOf
import io.github.hkvk.unabridged.audible.Account
import io.github.hkvk.unabridged.audible.Audible
import io.github.hkvk.unabridged.audible.Discord
import io.github.hkvk.unabridged.audible.bridge.Listening
import io.github.hkvk.unabridged.audible.storePage
import io.github.hkvk.unabridged.book.Book
import io.github.hkvk.unabridged.book.Bookmarks
import io.github.hkvk.unabridged.book.Covers
import io.github.hkvk.unabridged.book.JsonFile
import io.github.hkvk.unabridged.book.Library
import io.github.hkvk.unabridged.book.Places
import io.github.hkvk.unabridged.book.Shelf
import io.github.hkvk.unabridged.book.shelf
import io.github.hkvk.unabridged.discord.listeningTo
import io.github.hkvk.unabridged.discord.shareListening
import io.github.hkvk.unabridged.importing.AudioDocuments
import io.github.hkvk.unabridged.importing.AudioFileReader
import io.github.hkvk.unabridged.importing.Importer
import io.github.hkvk.unabridged.playback.NowPlaying
import io.github.hkvk.unabridged.playback.Playback
import io.github.hkvk.unabridged.readalong.ReadAlongs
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
private const val KEEP_SHELF_MS = 5_000L

/** Builds the parts of the app once and hands them out. */
class UnabridgedApp : Application() {
    val scope = MainScope()
    val settings by lazy { Settings(this) }
    val audible by lazy { Audible.get(this) }
    val downloadChoices by lazy { DownloadChoices(this, audible) }
    val accountWork by lazy { AccountWork(audible, scope) }
    private val coversDelegate = lazy {
        Covers(this) { id -> audible.library.books.value?.find { it.id == id }?.let { audible.library.cover(it) } ?: storeBooks.cover(id) }
    }
    val covers by coversDelegate
    val storeBooks by lazy { StoreBooks(audible.catalogue) }

    private val disk = Dispatchers.IO.limitedParallelism(1)
    val library by lazy { Library(JsonFile(File(filesDir, "library.json"), Library.serializer), scope, disk) }
    val places by lazy { Places(JsonFile(File(filesDir, "places.json"), Places.serializer), scope, disk) }
    val bookmarks by lazy { Bookmarks(JsonFile(File(filesDir, "bookmarks.json"), Bookmarks.serializer), scope, disk) }
    val importer by lazy { Importer(AudioDocuments(this), AudioFileReader(this), covers, library, scope) }
    val accountBooks by lazy { AccountBooks(audible, covers, places, settings, scope) }

    /**
     * Everything the pages show. Null for the blink it takes to read the library. The place in the book being played
     * changes every few seconds, so it is only kept up to date while a page is there to show it.
     */
    val shelf: StateFlow<Shelf?> by lazy {
        combine(library.books, places.all, accountBooks.listings) { onPhone, places, account ->
            onPhone?.let { shelf(it, places, account(places)) }
        }.flowOn(Dispatchers.Default).stateIn(scope, SharingStarted.WhileSubscribed(KEEP_SHELF_MS), null)
    }

    /** Everything that can be played. */
    private val books by lazy {
        combine(library.books.filterNotNull(), accountBooks.playable) { added, account -> added + account }
    }
    private val accountPlaces by lazy {
        val heardAgain = HeardAgain(
            isFinished = { asin -> audible.library.books.value?.find { it.asin == asin }?.finished == true },
            onAgain = { audible.library.setFinished(it, false) },
        )
        AccountPlaces(places, audible.listening, heardAgain) { asin ->
            audible.library.books.value?.find { it.asin == asin }?.let { it.finished to it.markedAt }
        }
    }
    val playback by lazy { Playback(this, audible, covers, books, accountPlaces, settings, scope) { markFinished(it.id, it.durationMs, true) } }
    val liveUpdates by lazy { LiveUpdateAccess(this) }
    val sleepAlert by lazy { SleepAlert(this, playback, settings, covers) }

    val discord by lazy { Discord(this, scope) }

    val readAlong by lazy { ReadAlongs(this, audible, playback, scope) }

    val updates by lazy { AppUpdate(this, scope) }

    override fun onCreate() {
        super.onCreate()
        downloadChoices
        updates
        sleepAlert.start(scope)
        scope.launch { audible.library.books.filterNotNull().collect { books -> accountPlaces.catchUp(books.map { it.asin }) } }
        scope.launch { keepContinueShortcut(this@UnabridgedApp, playback, covers) }
        scope.launch { shareListening(discord, playback.now, settings.speed, ::listening) }
    }

    @Suppress("DEPRECATION")
    override fun onTrimMemory(level: Int) {
        super.onTrimMemory(level)
        if (!coversDelegate.isInitialized()) return
        when {
            level >= TRIM_MEMORY_UI_HIDDEN || level == TRIM_MEMORY_RUNNING_CRITICAL || level == TRIM_MEMORY_RUNNING_LOW -> covers.freeMemory()
            level == TRIM_MEMORY_RUNNING_MODERATE -> covers.trimMemory()
        }
    }

    /** Finds a book to play. One from the account takes a moment to turn up after a start. */
    suspend fun findBook(id: String): Book? = withTimeoutOrNull(FIND_BOOK_MS) {
        books.mapNotNull { all -> all.find { it.id == id } }.first()
    }

    /** What Discord shows of [now]. */
    fun listening(now: NowPlaying, speed: Float): Listening {
        val book = audible.library.books.value?.find { it.id == now.book.id }
        val store = (audible.account.value as? Account.SignedIn)?.store
        val page = if (book == null || store == null) null else storePage(store, book.asin)
        return listeningTo(now, playback.positionMs, speed, book?.coverUrl, page)
    }

    /** Marks a book finished or not, here and on Audible. Every way to do so ends up here, playing to the end too. */
    fun markFinished(id: String, lengthMs: Long, finished: Boolean) {
        if (finished) places.finish(id, lengthMs) else places.startOver(id)
        asinOf(id)?.let { audible.library.setFinished(it, finished) }
    }

    /** Takes a book the listener added off the shelf. Its files stay on the phone. */
    fun remove(id: String) {
        library.remove(id)
        places.forget(id)
        bookmarks.forget(id)
        covers.delete(id)
        readAlong.forget(id)
    }
}

val Context.app: UnabridgedApp get() = applicationContext as UnabridgedApp
