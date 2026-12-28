package io.github.hkvk.unabridged.ui.sheet

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import io.github.hkvk.unabridged.R
import io.github.hkvk.unabridged.account.inWords
import io.github.hkvk.unabridged.audible.Download
import io.github.hkvk.unabridged.book.Listing
import io.github.hkvk.unabridged.book.spokenTime
import io.github.hkvk.unabridged.theme.Type
import io.github.hkvk.unabridged.ui.BookActions
import io.github.hkvk.unabridged.ui.kit.BookCover
import io.github.hkvk.unabridged.ui.kit.Text
import io.github.hkvk.unabridged.ui.pages.downloadNote

/**
 * What can be done with a book. [onItsPage] leaves out what the page behind the
 * sheet already offers.
 */
@Composable
fun BookSheet(
    state: SheetState,
    book: Listing,
    colors: SheetColors,
    onItsPage: Boolean,
    hasPdf: Boolean,
    actions: BookActions,
) = SheetHost(state, if (onItsPage) "More" else whereItIs(book), colors) {
    Column(Modifier.verticalScroll(rememberScrollState())) {
        if (!onItsPage) {
            About(book, colors)
            PlayRow(state, book, colors, actions)
        }
        ActionRow(R.drawable.ic_bookmark, "Bookmarks", "The moments you saved", colors) { state.showAbout(book.id, Sheet.BookmarksOf) }
        val isFinished = remember { book.finished }
        FinishedRow(isFinished, if (book.inProgress) "Takes it off Continue listening" else "Shows it with your finished books", colors) {
            state.hide()
            actions.markFinished(book.id, book.lengthMs, it)
        }
        if (hasPdf) {
            ActionRow(R.drawable.ic_library, "Companion PDF", "Extras that come with the audiobook", colors) {
                state.hide()
                actions.openPdf(book)
            }
        }
        if (!onItsPage) DownloadRow(book, colors, actions)
        RemoveRow(state, book, colors, actions)
    }
}

private fun whereItIs(book: Listing): String = when {
    book.book == null -> downloadNote(book.download)
    book.audible == null -> "From your own files"
    else -> "On this phone"
}

@Composable
private fun About(book: Listing, colors: SheetColors) {
    Row(Modifier.padding(horizontal = 12.dp), Arrangement.spacedBy(16.dp), Alignment.CenterVertically) {
        val quiet = colors.text.copy(alpha = 0.76f)
        BookCover(book.id, 14.dp, Modifier.size(96.dp))
        Column {
            Text(book.title, Type.rowTitle, color = colors.text, maxLines = 3)
            Text(book.author, Type.small, Modifier.padding(top = 4.dp), quiet, maxLines = 2)
            Text(spokenTime(book.lengthMs), Type.small, color = quiet)
        }
    }
    val about = aboutDownload(book)
    if (about != null) Text(about, Type.body, Modifier.padding(horizontal = 12.dp, vertical = 14.dp), colors.text)
}

@Composable
private fun PlayRow(state: SheetState, book: Listing, colors: SheetColors, actions: BookActions) {
    val download = book.download.takeIf { book.book == null }
    if (actions.opening == book.id) return ActionRow(R.drawable.ic_headphones, "Getting ready to play", "This takes a few seconds", colors) {}
    if (download is Download.Preparing || download is Download.Done) return
    val note = if (book.book == null) "Needs a connection while you listen" else "From where you left it"
    ActionRow(R.drawable.ic_headphones, "Play now", note, colors) {
        actions.play(book) { plays ->
            state.hide()
            if (plays) actions.showPlayer()
        }
    }
}

@Composable
private fun DownloadRow(book: Listing, colors: SheetColors, actions: BookActions) {
    if (book.book != null || book.audible?.downloadable != true) return
    when (book.download) {
        null -> ActionRow(R.drawable.ic_download, "Download", "Then it plays without a connection", colors) { actions.download(book) }
        is Download.Paused -> ActionRow(R.drawable.ic_download, "Carry on downloading", "From where it stopped", colors) { actions.download(book) }
        is Download.Waiting, is Download.Running ->
            ActionRow(R.drawable.ic_pause, "Pause", "Keeps what has been downloaded", colors) { actions.pauseDownload(book) }
        is Download.Preparing, is Download.Done -> Unit
    }
}

@Composable
private fun RemoveRow(state: SheetState, book: Listing, colors: SheetColors, actions: BookActions) {
    val (remove, note) = when {
        book.audible == null -> "Remove from library" to "${book.title} stays on your phone"
        book.book != null || book.download != null -> "Remove download" to "The book stays in your Audible library"
        else -> return
    }
    ActionRow(R.drawable.ic_delete, remove, note, colors) {
        state.hide()
        book.book?.let(actions::remove) ?: actions.removeDownload(book)
    }
}

private fun aboutDownload(book: Listing): String? {
    val stopped = (book.download as? Download.Paused)?.problem
    return when {
        book.audible?.downloadable == false -> "Audible doesn't let this one be downloaded."
        stopped != null -> stopped.inWords()
        else -> null
    }
}
