package io.github.hkvk.unabridged

import android.app.Application
import android.content.Context
import io.github.hkvk.unabridged.account.AbsBooks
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
import io.github.hkvk.unabridged.audible.ReadingLog
import io.github.hkvk.unabridged.audible.bridge.HeardBook
import io.github.hkvk.unabridged.audible.bridge.Listening
import io.github.hkvk.unabridged.audible.storePage
import io.github.hkvk.unabridged.audiobookshelf.AbsManager
import io.github.hkvk.unabridged.audiobookshelf.isAbsBookId
import io.github.hkvk.unabridged.audiobookshelf.parseAbsId
import io.github.hkvk.unabridged.book.Book
import io.github.hkvk.unabridged.book.Bookmarks
import io.github.hkvk.unabridged.book.Covers
import io.github.hkvk.unabridged.book.JsonFile
import io.github.hkvk.unabridged.book.Library
import io.github.hkvk.unabridged.book.Listing
import io.github.hkvk.unabridged.book.Place
import io.github.hkvk.unabridged.book.Places
import io.github.hkvk.unabridged.book.SetAside
import io.github.hkvk.unabridged.book.SetAsideBooks
import io.github.hkvk.unabridged.book.Shelf
import io.github.hkvk.unabridged.book.shelf
import io.github.hkvk.unabridged.book.withEpisodes
import io.github.hkvk.unabridged.discord.listeningTo
import io.github.hkvk.unabridged.discord.shareListening
import io.github.hkvk.unabridged.feedback.Conversations
import io.github.hkvk.unabridged.importing.AudioDocuments
import io.github.hkvk.unabridged.importing.AudioFileReader
import io.github.hkvk.unabridged.importing.Importer
import io.github.hkvk.unabridged.playback.NowPlaying
import io.github.hkvk.unabridged.playback.Playback
import io.github.hkvk.unabridged.readalong.ReadAlongs
import io.github.hkvk.unabridged.readinglog.heardBook
import io.github.hkvk.unabridged.readinglog.logListening
import io.github.hkvk.unabridged.sleepalert.LiveUpdateAccess
import io.github.hkvk.unabridged.sleepalert.SleepAlert
import java.io.File
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.MainScope
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.filterNotNull
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.flowOn
import kotlinx.coroutines.flow.map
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
    val audible by lazy { Audible.get(this).also { it.listening.syncing = settings.audibleSync.value } }
    val abs by lazy { AbsManager(this, scope, syncing = { settings.absSync.value }) { downloadChoices.wifiOnly.value } }
    val downloadChoices by lazy { DownloadChoices(this, audible) }
    val accountWork by lazy { AccountWork(audible, scope) }
    private val coversDelegate = lazy {
        Covers(this) { id ->
            audible.library.findById(id)?.let { audible.library.cover(it) }
                ?: abs.books.value?.find { it.id == id }?.let { abs.coverFile(it.itemId) }
                ?: abs.episodes.value[id]?.let { abs.coverFile(it.itemId) }
                ?: storeBooks.cover(id)
        }
    }
    val covers by coversDelegate
    val storeBooks by lazy { StoreBooks(audible.catalogue) }

    private val disk = Dispatchers.IO.limitedParallelism(1)
    val library by lazy { Library(JsonFile(File(filesDir, "library.json"), Library.serializer), scope, disk) }
    val places by lazy { Places(JsonFile(File(filesDir, "places.json"), Places.serializer), scope, disk) }
    val bookmarks by lazy { Bookmarks(JsonFile(File(filesDir, "bookmarks.json"), Bookmarks.serializer), scope, disk) }
    val setAside by lazy { SetAsideBooks(JsonFile(File(filesDir, "set-aside.json"), SetAside.serializer()), scope, disk) }
    val conversations by lazy { Conversations(JsonFile(File(filesDir, "feedback.json"), Conversations.serializer), scope, disk) }
    val importer by lazy { Importer(AudioDocuments(this), AudioFileReader(this), covers, library, scope) }
    val accountBooks by lazy { AccountBooks(audible, covers, places, settings, scope) }
    val absBooks by lazy { AbsBooks(abs, covers, places, scope) }

    /**
     * Everything the pages show. Null for the blink it takes to read the library. The place in the book being played
     * changes every few seconds, so it is only kept up to date while a page is there to show it.
     */
    val shelf: StateFlow<Shelf?> by lazy {
        combine(library.books, places.all, accountBooks.listings, absBooks.listings, episodes) { onPhone, places, account, absList, eps ->
            onPhone?.let { shelf(it, places, account(places), absList(places)).withEpisodes(eps.values) }
        }.combine(setAside.all) { shelf, aside -> shelf?.copy(aside = aside) }.flowOn(Dispatchers.Default).stateIn(scope, SharingStarted.WhileSubscribed(KEEP_SHELF_MS), null)
    }

    /** Known podcast episodes across Audible and Audiobookshelf, keyed by `Listing.id`. */
    val episodes: StateFlow<Map<String, Listing>> by lazy {
        combine(places.all, accountBooks.episodeListings, absBooks.episodeListings) { places, audibleEps, absEps ->
            audibleEps(places) + absEps(places)
        }.flowOn(Dispatchers.Default).stateIn(scope, SharingStarted.Eagerly, emptyMap())
    }

    /** Finds a book on the shelf or a known podcast episode by ID. */
    fun findListing(id: String): Listing? = shelf.value?.books?.find { it.id == id } ?: episodes.value[id]

    /** Everything that can be played. */
    private val books by lazy {
        combine(library.books.filterNotNull(), accountBooks.playable, absBooks.playable) { added, account, absPlayable ->
            added + account + absPlayable
        }
    }
    private val accountPlaces by lazy {
        val heardAgain = HeardAgain(
            isFinished = { asin -> audible.library.find(asin)?.finished == true },
            onAgain = { audible.library.setFinished(it, false) },
        )
        AccountPlaces(
            places = places,
            listening = audible.listening,
            heardAgain = heardAgain,
            onAbsListening = absBooks::recordListening,
            onAbsSeedPlace = absBooks::seedPlaceOnOpen,
            onAbsCheckRemote = absBooks::checkRemote,
            onAbsFollow = { absBooks.follow(it)?.positionMs },
            onAbsSave = absBooks::saveProgress,
        ) { asin ->
            audible.library.find(asin)?.let { it.finished to it.markedAt }
        }
    }
    val playback by lazy {
        Playback(
            context = this,
            audible = audible,
            covers = covers,
            books = books,
            places = accountPlaces,
            settings = settings,
            scope = scope,
            absAuthHeader = abs::authHeaderFor,
            absRefreshHeader = abs::refreshAuthHeaderFor,
            absAllowCleartext = abs::isAllowedCleartextUrl,
            isAbsDownloaded = { bookId ->
                parseAbsId(bookId)?.let { abs.downloadedParts(it.itemId, it.episodeId) != null } == true
            },
            onAbsCloseSession = absBooks::closeSession,
        ) { markFinished(it.id, it.durationMs, true) }
    }
    val liveUpdates by lazy { LiveUpdateAccess(this) }
    val sleepAlert by lazy { SleepAlert(this, playback, settings, covers) }

    val discord by lazy { Discord(this, scope) }

    val readingLog by lazy { ReadingLog(this, scope, bookOrbit = BuildConfig.OFFER_BOOKORBIT) }

    val readAlong by lazy { ReadAlongs(this, audible, abs, playback, scope) }

    val updates by lazy { AppUpdate(this, scope) }

    override fun onCreate() {
        super.onCreate()
        downloadChoices
        updates
        sleepAlert.start(scope)
        scope.launch {
            audible.library.books.filterNotNull().collect { books ->
                accountPlaces.catchUp(books.map { it.asin } + audible.library.episodes.value.keys)
            }
        }
        absBooks.mergeBookmarksInto(bookmarks)
        scope.launch {
            playback.now.map { now -> now?.takeIf { it.playing }?.book?.id }.distinctUntilChanged().filterNotNull().collect(setAside::bringBack)
        }
        scope.launch { keepContinueShortcut(this@UnabridgedApp, playback, covers) }
        scope.launch { shareListening(discord, playback.now, settings.speed, ::listening) }
        scope.launch {
            logListening(playback.now, playback::positionMs) { now, positionMs, settled ->
                heard(now.book.id, now.book.title, now.book.author, now.book.durationMs)?.let { readingLog.hear(it, positionMs, settled = settled) }
            }
        }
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
        val book = audible.library.findById(now.book.id)
        val coverUrl = book?.coverUrl ?: book?.parentAsin?.let { audible.library.find(it)?.coverUrl }
        val store = (audible.account.value as? Account.SignedIn)?.store
        val page = if (book == null || store == null) null else storePage(store, book.asin)
        return listeningTo(now, playback.positionMs, speed, coverUrl, page)
    }

    /** Shares Audible listening with other devices or not. On again, it catches up at once. */
    fun setAudibleSync(on: Boolean) {
        settings.setAudibleSync(on)
        audible.listening.syncing = on
        if (on) accountWork.refresh(asked = true)
    }

    /** The same for Audiobookshelf. */
    fun setAbsSync(on: Boolean) {
        if (on) absBooks.restartListeningTime()
        settings.setAbsSync(on)
        if (on) abs.refresh() else absBooks.forgetElsewhere()
    }

    /** A book as the reading log hears of it. Null for a podcast. */
    private fun heard(id: String, title: String, author: String, lengthMs: Long): HeardBook? =
        heardBook(id, title, author, lengthMs, audible.library.findById(id), abs.books.value?.find { it.id == id } ?: abs.episodes.value[id])

    /** Marks a book finished or not, here and on Audible or Audiobookshelf. Every way to do so ends up here, playing to the end too. */
    fun markFinished(id: String, lengthMs: Long, finished: Boolean) {
        if (finished) places.finish(id, lengthMs) else places.startOver(id)
        if (!finished) readingLog.unfinish(id)
        if (finished) {
            // The player's own copy, as nothing keeps the shelf up to date while the app is in the background.
            val book = playback.now.value?.book?.takeIf { it.id == id }
            val title = book?.title ?: findListing(id)?.title
            val author = book?.author ?: findListing(id)?.author
            if (title != null && author != null) heard(id, title, author, lengthMs)?.let { readingLog.hear(it, lengthMs, finished = true, settled = true) }
        }
        asinOf(id)?.let { audible.library.setFinished(it, finished) }
        if (isAbsBookId(id)) absBooks.setFinished(id, if (finished) lengthMs else 0L, lengthMs, finished)
    }

    /** Takes back that a book was marked finished, and gives it the place it had [before]. */
    fun undoFinished(id: String, lengthMs: Long, before: Place?) {
        // Without a time it is worked out from Audible's percentage. Audible still has the exact one.
        val heard = before?.takeIf { it.updatedAt > 0 }
        places.restore(id, heard)
        readingLog.unfinish(id)
        asinOf(id)?.let {
            audible.library.setFinished(it, false, keepsPlace = true)
            if (heard != null) audible.listening.heard(it, heard.positionMs, now = true)
        }
        if (isAbsBookId(id)) absBooks.setFinished(id, before?.positionMs ?: 0, lengthMs, false)
    }

    /** Takes a book the listener added off the shelf. Its files stay on the phone. */
    fun remove(id: String) {
        library.remove(id)
        places.forget(id)
        bookmarks.forget(id)
        setAside.forget(id)
        covers.delete(id)
        readAlong.forget(id)
    }
}

val Context.app: UnabridgedApp get() = applicationContext as UnabridgedApp
