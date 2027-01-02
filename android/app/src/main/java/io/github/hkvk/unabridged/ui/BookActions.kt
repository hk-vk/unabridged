package io.github.hkvk.unabridged.ui

import android.Manifest
import android.net.Uri
import android.os.Build
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts.OpenDocumentTree
import androidx.activity.result.contract.ActivityResultContracts.OpenMultipleDocuments
import androidx.activity.result.contract.ActivityResultContracts.RequestPermission
import androidx.compose.foundation.text.input.setTextAndPlaceCursorAtEnd
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import kotlinx.coroutines.launch
import io.github.hkvk.unabridged.UnabridgedApp
import io.github.hkvk.unabridged.account.bookId
import io.github.hkvk.unabridged.audible.Account
import io.github.hkvk.unabridged.audible.BookDetails
import io.github.hkvk.unabridged.audible.Download
import io.github.hkvk.unabridged.audiobookshelf.AbsAccount
import io.github.hkvk.unabridged.audiobookshelf.AbsDownload
import io.github.hkvk.unabridged.audiobookshelf.bridge.AbsException
import io.github.hkvk.unabridged.book.Book
import io.github.hkvk.unabridged.book.Filter
import io.github.hkvk.unabridged.book.Listing
import io.github.hkvk.unabridged.book.Place
import io.github.hkvk.unabridged.ui.dock.Tab
import io.github.hkvk.unabridged.ui.player.DOCKED
import io.github.hkvk.unabridged.ui.settings.SettingsScreen
import io.github.hkvk.unabridged.ui.sheet.Sheet
import io.github.hkvk.unabridged.ui.sheet.markFinished
import io.github.hkvk.unabridged.ui.sheet.removeAllDownloads
import io.github.hkvk.unabridged.ui.sheet.removeDownload
import io.github.hkvk.unabridged.ui.sheet.removeDownloads
import io.github.hkvk.unabridged.ui.sheet.removeFromLibrary

/** Some file managers don't know M4B and call it plain data. */
private val audioTypes = arrayOf("audio/*", "video/mp4", "application/ogg", "application/octet-stream")

/** How far in, in percent, a place is worth asking about. Before it there is nothing to lose, and after it only the credits. */
private val PARTWAY = 1..95

/** Something just done, as [text] tells it, and how to take it back. */
class Undoable(val text: String, val undo: () -> Unit)

/** What a listener can do with books from any page. */
@Stable
class BookActions(
    private val app: UnabridgedApp,
    private val stage: Stage,
    val chooseFiles: () -> Unit,
    val chooseFolder: () -> Unit,
    /** Asks to show notifications if Android needs that, so a download's progress is seen. */
    private val askToNotify: () -> Unit,
) {
    /** The id of the book Audible/ABS is being asked for, which takes a few seconds. */
    var opening by mutableStateOf<String?>(null)
        private set
    private var playRequestId = 0

    /** What was last taken off a list or put back, until that can no longer be undone. */
    var undoable by mutableStateOf<Undoable?>(null)
        private set

    /** Opens the book's own page, or the parent podcast page for an episode. */
    fun open(listing: Listing) {
        val parentId = listing.parentId?.takeIf { id ->
            app.shelf.value?.books?.any { it.id == id && it.hasEpisodes } == true
        }
        stage.bookPage.open(parentId ?: listing.id)
    }

    /** Opens the page of a book from the store, which is the listener's own page of it if they have it. */
    fun open(book: BookDetails) = stage.bookPage.open(book)

    /** Only a book the listener has can be more than looked at. */
    fun showMore(book: BookDetails) {
        app.shelf.value?.books?.find { it.id == book.bookId }?.let(::showMore)
    }

    /** Lets every book tracker hear of a book, or none. */
    fun log(bookId: String, logged: Boolean) = app.readingLog.keepPrivate(bookId, !logged)

    /** Keeps a book off the listener's Discord profile, or lets it be shown there. */
    fun hideOnDiscord(bookId: String, hidden: Boolean) {
        val choices = app.discord.sharing.value?.choices ?: return
        val others = choices.hiddenBooks - bookId
        app.discord.choose(choices.copy(hiddenBooks = if (hidden) others + bookId else others))
    }

    /** Takes a book off Continue listening. Playing it puts it back. */
    fun removeFromListening(id: String) {
        app.setAside.remove(id)
        undoable = Undoable("Removed. Play it to bring it back.") { app.setAside.bringBack(id) }
    }

    /** Starts picking several books in the library, with this one first. */
    fun select(listing: Listing) {
        stage.dock.setShrunk(false)
        stage.selecting.start(listing.id)
    }

    fun hide(listing: Listing) = hide(listOf(listing))

    /** Hides books from the library. Search still finds them. */
    fun hide(books: List<Listing>) {
        val ids = books.map { it.id }
        stage.selecting.stop()
        app.setAside.hide(ids)
        undoable = Undoable(books.singleOrNull()?.let { "${it.title} is hidden" } ?: "${books.size} books hidden") { bringOutOfHiding(ids) }
    }

    fun showAgain(listing: Listing) = showAgain(listOf(listing))

    fun showAgain(books: List<Listing>) {
        val ids = books.map { it.id }
        stage.selecting.stop()
        bringOutOfHiding(ids)
        undoable = Undoable(
            books.singleOrNull()?.let { "${it.title} is back in your library" } ?: "${books.size} books are back in your library",
        ) { app.setAside.hide(ids) }
    }

    /** With no other hidden book to show, the library goes back to the rest. */
    private fun bringOutOfHiding(ids: List<String>) {
        val hidden = app.shelf.value?.fromSource(app.settings.sourceFilter.value)?.hidden.orEmpty()
        if (hidden.all { it.id in ids } && Filter.Hidden in app.settings.libraryView.value.filters) removeFilter(Filter.Hidden)
        app.setAside.showAgain(ids)
    }

    /** Opens the library at the hidden books. */
    fun showHidden() {
        app.settings.setLibraryView(app.settings.libraryView.value.copy(filters = setOf(Filter.Hidden)))
        stage.dock.choose(Tab.Library)
    }

    fun undo() {
        undoable?.undo?.invoke()
        undoable = null
    }

    fun undoSeen() {
        undoable = null
    }

    /** Brings up what else can be done with a book. */
    fun showMore(listing: Listing) = stage.sheet.showAbout(listing.id)

    fun playOrPause(listing: Listing) {
        if (listing.hasEpisodes) return open(listing)
        val now = app.playback.now.value
        if (now?.book?.id == listing.id && now.playing) return app.playback.pause()
        play(listing)
    }

    /** Plays a book from where it was left, or from [atMs]. [then] gets whether it could. */
    fun play(listing: Listing, atMs: Long? = null, then: (Boolean) -> Unit = {}) {
        if (listing.hasEpisodes) {
            open(listing)
            then(false)
            return
        }
        val requestId = ++playRequestId
        val book = playable(listing)
        if (book != null) {
            opening = null
            start(book, atMs)
            then(true)
            return
        }
        stream(listing, atMs, requestId, then)
    }

    private fun start(book: Book, atMs: Long?) {
        app.playback.open(book)
        if (atMs != null) app.playback.jumpTo(atMs)
        app.playback.play()
    }

    /** Plays a book that isn't on this phone as it arrives. */
    private fun stream(listing: Listing, atMs: Long?, requestId: Int, then: (Boolean) -> Unit) {
        val wanted = listing.audible
        if (wanted != null) {
            opening = listing.id
            app.accountWork.stream(app.accountBooks, wanted, atMs) { book ->
                if (requestId != playRequestId) {
                    then(false)
                    return@stream
                }
                opening = null
                if (book != null) start(book, atMs)
                then(book != null)
            }
            return
        }
        val absWanted = listing.absBook ?: return
        opening = listing.id
        app.scope.launch {
            var book: Book? = null
            try {
                book = app.absBooks.stream(absWanted)
            } catch (e: AbsException) {
                if (requestId == playRequestId) {
                    app.abs.showNotice(
                        when (e) {
                            is AbsException.Offline -> "Couldn’t reach Audiobookshelf. Check your connection."
                            is AbsException.Unauthorized -> "Your Audiobookshelf session expired. Sign in again in Settings."
                            else -> "Couldn’t start streaming ${absWanted.title}."
                        },
                    )
                }
            } finally {
                if (requestId == playRequestId) {
                    opening = null
                }
            }
            if (requestId != playRequestId) {
                then(false)
                return@launch
            }
            if (book != null) start(book, atMs)
            then(book != null)
        }
    }

    /** The book as the player can open it now: from this phone, or because it is already streaming. */
    private fun playable(listing: Listing): Book? =
        listing.book ?: app.playback.now.value?.book?.takeIf { it.id == listing.id }

    fun isFinished(book: Book): Boolean = listingOf(book)?.finished == true

    /** Asks first when that would lose the listener's place partway through. */
    fun markFinished(id: String, finished: Boolean) {
        val listing = listingOf(id) ?: return
        val positionMs = if (isOpen(id)) app.playback.positionMs else listing.positionMs
        val percent = (positionMs * 100 / listing.lengthMs.coerceAtLeast(1)).toInt()
        if (finished && percent in PARTWAY) stage.sheet.ask(markFinished(listing.title, percent) { mark(listing, true) })
        else mark(listing, finished)
    }

    /** Marks several books without asking, as Undo gives each its place back. */
    fun markFinished(books: List<Listing>, finished: Boolean) {
        val before = books.map { book ->
            val place = book.place
            book to if (isOpen(book.id)) Place(app.playback.positionMs, place?.updatedAt ?: 0, place?.finished == true) else place
        }
        stage.selecting.stop()
        books.forEach { mark(it, finished) }
        val what = books.singleOrNull()?.title ?: "${books.size} books"
        undoable = Undoable("$what marked as ${if (finished) "finished" else "unfinished"}") {
            before.forEach { (book, place) -> if (finished) undoFinished(book, place) else mark(book, true) }
        }
    }

    private fun undoFinished(listing: Listing, place: Place?) {
        app.undoFinished(listing.id, listing.lengthMs, place)
        if (isOpen(listing.id)) app.playback.jumpTo(place?.positionMs ?: 0)
    }

    private fun mark(listing: Listing, finished: Boolean) {
        val isOpen = isOpen(listing.id)
        if (finished) stage.player.go(DOCKED)
        if (isOpen && finished) return app.playback.markFinished()
        app.markFinished(listing.id, listing.lengthMs, finished)
        if (isOpen) app.playback.startOver()
    }

    private fun isOpen(id: String) = app.playback.now.value?.book?.id == id

    fun showPlayer() = stage.showPlayer()

    fun openPdf(listing: Listing) {
        listing.audible?.let { book -> app.accountWork.companionPdf(book) { showPdf(app, it, listing.title) } }
    }

    fun download(listing: Listing) {
        askToNotify()
        startDownload(listing)
    }

    /** Downloads several books. Undo stops them, and keeps what an earlier try had of one. */
    fun download(books: List<Listing>) {
        stage.selecting.stop()
        askToNotify()
        books.forEach(::startDownload)
        undoable = Undoable("Downloading ${books.singleOrNull()?.title ?: "${books.size} books"}") {
            books.forEach { if (it.download is Download.Paused || it.absDownload is AbsDownload.Paused) pauseDownload(it) else removeDownload(it) }
        }
    }

    private fun startDownload(listing: Listing) {
        listing.audible?.let {
            if (it.parentAsin != null) app.audible.library.keepEpisode(it)
            app.audible.downloads.start(it)
        }
        listing.absBook?.let { app.abs.download(it.itemId, it.episodeId) }
    }

    fun pauseDownload(listing: Listing) {
        listing.audible?.let { app.audible.downloads.pause(it.asin) }
        listing.absBook?.let { app.abs.pauseDownload(it.itemId, it.episodeId) }
    }

    private fun removeDownload(listing: Listing) {
        // Or the next start would bring it back to the player as a streamed book.
        if (listing.book != null && app.settings.lastBookId == listing.id) app.settings.lastBookId = null
        listing.audible?.let { app.accountWork.removeDownload(it.asin) }
        listing.absBook?.let { app.abs.removeDownload(it.itemId, it.episodeId) }
    }

    fun isStreamed(book: Book): Boolean = listingOf(book).let { (it?.audible != null || it?.absBook != null) && it.book == null }

    /** Whether the book came from an account, where it stays. */
    fun isDownload(book: Book): Boolean = listingOf(book).let { it?.audible != null || it?.absBook != null }

    /** Asks, and then takes the book off the phone, or off the shelf when the listener added it. */
    fun askToRemove(id: String) {
        val listing = listingOf(id) ?: return
        val remote = listing.audible != null || listing.absBook != null
        val away = {
            if (isOpen(id)) stage.player.go(DOCKED)
            if (remote) removeDownload(listing) else listing.book?.let { app.remove(it.id) }
        }
        stage.sheet.ask(
            if (remote) removeDownload(listing.title, arrived = listing.book != null, fromAbs = listing.absBook != null) { away() }
            else removeFromLibrary(listing.title) { away() },
        )
    }

    fun askToRemoveDownloads(books: List<Listing>) = stage.sheet.ask(
        removeDownloads(books.size) {
            stage.selecting.stop()
            if (books.any { isOpen(it.id) }) stage.player.go(DOCKED)
            books.forEach(::removeDownload)
        },
    )

    fun askToRemoveAllDownloads() = stage.sheet.ask(
        removeAllDownloads {
            (app.shelf.value?.books.orEmpty() + app.episodes.value.values)
                .distinctBy { it.id }
                .filter { it.download is Download.Done || it.absDownload is AbsDownload.Done }
                .forEach(::removeDownload)
        },
    )

    private fun listingOf(book: Book): Listing? = listingOf(book.id)

    private fun listingOf(id: String): Listing? = app.findListing(id)

    fun addBooks() = stage.sheet.show(Sheet.AddBooks)

    fun chooseView() = stage.sheet.show(Sheet.View)

    fun showAllBooks() = app.settings.setLibraryView(app.settings.libraryView.value.clearFilters())

    fun removeFilter(filter: Filter) = app.settings.setLibraryView(app.settings.libraryView.value.without(filter))

    fun openSettings() = stage.settings.open()

    fun openSourceSwitcher() = stage.sheet.show(Sheet.Source)

    fun connectAbs() = stage.settings.open(SettingsScreen.AbsSignIn)

    fun fetchAgain() {
        app.accountWork.refresh()
        app.abs.refresh()
    }

    /** Looks for new books because the listener pulled the page down. */
    fun lookForBooks() {
        if (app.audible.account.value is Account.SignedIn) app.accountWork.refresh(asked = true)
        if (app.abs.account.value is AbsAccount.Connected) app.abs.refresh()
    }

    /** Shows the books with [words] in them, the listener's own and Audible's. */
    fun search(words: String) {
        stage.query.setTextAndPlaceCursorAtEnd(words)
        stage.dock.openSearch(typing = false)
        stage.bookPage.close()
    }

    fun signIn() = if (app.audible.account.value == Account.SignedOut) stage.settings.open(SettingsScreen.SignIn) else signInAgain()

    /** Audible takes no new sign-in while it still holds the old one. */
    fun signInAgain() = app.accountWork.signOut { stage.settings.open(SettingsScreen.SignIn) }
}

@Composable
fun rememberBookActions(app: UnabridgedApp, stage: Stage): BookActions {
    val files = rememberLauncherForActivityResult(OpenMultipleDocuments()) { uris: List<Uri> ->
        if (uris.isNotEmpty()) app.importer.addFiles(uris)
    }
    val folder = rememberLauncherForActivityResult(OpenDocumentTree()) { tree ->
        if (tree != null) app.importer.addFolder(tree)
    }
    val notify = rememberLauncherForActivityResult(RequestPermission()) {}
    val askToNotify = {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU && !app.liveUpdates.notificationsOn) notify.launch(Manifest.permission.POST_NOTIFICATIONS)
    }
    return remember(app, stage) { BookActions(app, stage, { files.launch(audioTypes) }, { folder.launch(null) }, askToNotify) }
}
