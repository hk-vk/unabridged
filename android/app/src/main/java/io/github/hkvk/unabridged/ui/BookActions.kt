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
import io.github.hkvk.unabridged.UnabridgedApp
import io.github.hkvk.unabridged.account.bookId
import io.github.hkvk.unabridged.audible.Account
import io.github.hkvk.unabridged.audible.BookDetails
import io.github.hkvk.unabridged.audible.Download
import io.github.hkvk.unabridged.book.Book
import io.github.hkvk.unabridged.book.Filter
import io.github.hkvk.unabridged.book.Listing
import io.github.hkvk.unabridged.ui.settings.SettingsScreen
import io.github.hkvk.unabridged.ui.sheet.Sheet

/** Some file managers don't know M4B and call it plain data. */
private val audioTypes = arrayOf("audio/*", "video/mp4", "application/ogg", "application/octet-stream")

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
    /** The id of the book Audible is being asked for, which takes a few seconds. */
    var opening by mutableStateOf<String?>(null)
        private set

    /** Opens the book's own page. */
    fun open(listing: Listing) = stage.bookPage.open(listing.id)

    /** Opens the page of a book from the store, which is the listener's own page of it if they have it. */
    fun open(book: BookDetails) = stage.bookPage.open(book)

    /** Only a book the listener has can be more than looked at. */
    fun showMore(book: BookDetails) {
        app.shelf.value?.books?.find { it.id == book.bookId }?.let(::showMore)
    }

    /** Brings up what else can be done with a book. */
    fun showMore(listing: Listing) = stage.sheet.showAbout(listing.id)

    fun playOrPause(listing: Listing) {
        val now = app.playback.now.value
        if (now?.book?.id == listing.id && now.playing) return app.playback.pause()
        play(listing)
    }

    /** Plays a book from where it was left, or from [atMs]. [then] gets whether it could. */
    fun play(listing: Listing, atMs: Long? = null, then: (Boolean) -> Unit = {}) {
        val book = playable(listing) ?: return stream(listing, atMs, then)
        start(book, atMs)
        then(true)
    }

    private fun start(book: Book, atMs: Long?) {
        app.playback.open(book)
        if (atMs != null) app.playback.jumpTo(atMs)
        app.playback.play()
    }

    /** Plays a book that isn't on this phone as it arrives. */
    private fun stream(listing: Listing, atMs: Long?, then: (Boolean) -> Unit) {
        val wanted = listing.audible ?: return
        if (opening != null) return
        opening = listing.id
        app.accountWork.stream(app.accountBooks, wanted, atMs) { book ->
            opening = null
            if (book != null) start(book, atMs)
            then(book != null)
        }
    }

    /** The book as the player can open it now: from this phone, or because it is already streaming. */
    private fun playable(listing: Listing): Book? =
        listing.book ?: app.playback.now.value?.book?.takeIf { it.id == listing.id }

    fun isFinished(book: Book): Boolean = listingOf(book)?.finished == true

    fun markFinished(id: String, lengthMs: Long, finished: Boolean) {
        val isOpen = app.playback.now.value?.book?.id == id
        if (isOpen && finished) return app.playback.markFinished()
        app.markFinished(id, lengthMs, finished)
        if (isOpen) app.playback.startOver()
    }

    fun showPlayer() = stage.showPlayer()

    fun openPdf(listing: Listing) {
        listing.audible?.let { book -> app.accountWork.companionPdf(book) { showPdf(app, it, listing.title) } }
    }

    fun download(listing: Listing) {
        askToNotify()
        listing.audible?.let { app.audible.downloads.start(it) }
    }

    fun pauseDownload(listing: Listing) {
        listing.audible?.let { app.audible.downloads.pause(it.asin) }
    }

    fun removeDownload(listing: Listing) {
        // Or the next start would bring it back to the player as a streamed book.
        if (listing.book != null && app.settings.lastBookId == listing.id) app.settings.lastBookId = null
        listing.audible?.let { app.accountWork.removeDownload(it.asin) }
    }

    fun isStreamed(book: Book): Boolean = listingOf(book).let { it?.audible != null && it.book == null }

    /** Whether the book came from the account, where it stays. */
    fun isDownload(book: Book): Boolean = listingOf(book)?.audible != null

    /** Takes the open book off the phone, or off the shelf when the listener added it. */
    fun remove(book: Book) {
        val listing = listingOf(book)
        if (listing?.audible != null) removeDownload(listing) else app.remove(book)
    }

    private fun listingOf(book: Book): Listing? = app.shelf.value?.books?.find { it.id == book.id }

    fun addBooks() = stage.sheet.show(Sheet.AddBooks)

    fun chooseView() = stage.sheet.show(Sheet.View)

    fun showAllBooks() = app.settings.setLibraryView(app.settings.libraryView.value.copy(filter = Filter.All))

    fun openSettings() = stage.settings.open()

    fun fetchAgain() = app.accountWork.refresh()

    /** Looks for new books because the listener pulled the page down. */
    fun lookForBooks() {
        if (app.audible.account.value is Account.SignedIn) app.accountWork.refresh(asked = true)
    }

    /** Shows the books with [words] in them, the listener's own and Audible's. */
    fun search(words: String) {
        stage.query.setTextAndPlaceCursorAtEnd(words)
        stage.dock.openSearch(typing = false)
        stage.bookPage.close()
    }

    fun removeAllDownloads() = app.shelf.value?.books.orEmpty().filter { it.download is Download.Done }.forEach(::removeDownload)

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
