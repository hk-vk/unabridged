package io.github.hkvk.unabridged.ui.sheet

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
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

/** A book from the account that isn't on this phone, with what can be done about it. */
@Composable
fun AccountBookSheet(state: SheetState, book: Listing, colors: SheetColors, actions: BookActions) = SheetHost(state, downloadNote(book.download), colors) {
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
    if (actions.opening == book.id) ActionRow(R.drawable.ic_headphones, "Getting ready to play", "This takes a few seconds", colors) {}
    else if (book.download !is Download.Preparing && book.download !is Download.Done) {
        ActionRow(R.drawable.ic_headphones, "Play now", "Needs a connection while you listen", colors) {
            actions.stream(book) { plays ->
                state.hide()
                if (plays) actions.showPlayer()
            }
        }
    }
    val isFinished = remember { book.finished }
    FinishedRow(isFinished, if (book.inProgress) "Takes it off Continue listening" else "Shows it with your finished books", colors) {
        state.hide()
        actions.markFinished(book.id, book.lengthMs, it)
    }
    if (book.audible?.downloadable != true) return@SheetHost
    when (book.download) {
        null -> ActionRow(R.drawable.ic_download, "Download", "Then it plays without a connection", colors) { actions.download(book) }
        is Download.Paused -> ActionRow(R.drawable.ic_download, "Carry on downloading", "From where it stopped", colors) { actions.download(book) }
        is Download.Waiting, is Download.Running ->
            ActionRow(R.drawable.ic_pause, "Pause", "Keeps what has been downloaded", colors) { actions.pauseDownload(book) }
        is Download.Preparing, is Download.Done -> Unit
    }
    if (book.download != null) {
        ActionRow(R.drawable.ic_delete, "Remove download", "The book stays in your Audible library", colors) {
            state.hide()
            actions.removeDownload(book)
        }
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
