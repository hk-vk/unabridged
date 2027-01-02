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
import io.github.hkvk.unabridged.audiobookshelf.AbsDownload
import io.github.hkvk.unabridged.book.Listing
import io.github.hkvk.unabridged.book.spokenTime
import io.github.hkvk.unabridged.theme.Type
import io.github.hkvk.unabridged.ui.BookActions
import io.github.hkvk.unabridged.ui.kit.BookCover
import io.github.hkvk.unabridged.ui.kit.Text
import io.github.hkvk.unabridged.ui.pages.listingDownloadNote
import io.github.hkvk.unabridged.ui.pages.sourceShortLabel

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
    /** Whether Discord never shows it, or null when nothing is shared there. */
    hiddenOnDiscord: Boolean?,
    /** Whether book trackers hear of it, or null when there is none to tell. */
    isLogged: Boolean?,
    /** Whether it is one to carry on with, on Home. */
    continues: Boolean,
    /** Whether it is hidden from the library, or null for an episode, which goes with its podcast. */
    isHidden: Boolean?,
    /** Whether it is in the library behind the sheet, where several can be picked. */
    canSelect: Boolean,
    actions: BookActions,
) = SheetHost(
    state,
    when {
        onItsPage -> "More"
        book.hasEpisodes -> "Podcast"
        book.isEpisode -> listingDownloadNote(book) ?: "Episode"
        else -> listingDownloadNote(book) ?: "Book"
    },
    colors,
) {
    Column(Modifier.verticalScroll(rememberScrollState())) {
        if (!onItsPage) {
            About(book, colors)
            if (book.hasEpisodes) {
                ActionRow(R.drawable.ic_library, "View episodes", null, colors) {
                    state.hide()
                    actions.open(book)
                }
            } else {
                PlayRow(state, book, colors, actions)
            }
        }
        if (canSelect) {
            ActionRow(R.drawable.ic_finished, "Select", "Pick more books to hide, finish or download together", colors) {
                state.hide()
                actions.select(book)
            }
        }
        if (book.hasEpisodes) {
            HideRow(state, book, isHidden, colors, actions)
            return@Column
        }
        ActionRow(R.drawable.ic_bookmark, "Bookmarks", null, colors) { state.showAbout(book.id, Sheet.BookmarksOf) }
        val isFinished = remember { book.finished }
        FinishedRow(isFinished, colors) {
            state.hide()
            actions.markFinished(book.id, it)
        }
        LoggedRow(isLogged, colors) {
            state.hide()
            actions.log(book.id, it)
        }
        if (hasPdf) {
            ActionRow(R.drawable.ic_library, "Companion PDF", null, colors) {
                state.hide()
                actions.openPdf(book)
            }
        }
        if (hiddenOnDiscord != null) {
            val label = if (hiddenOnDiscord) "Show on Discord" else "Hide from Discord"
            ActionRow(R.drawable.ic_discord, label, null, colors) {
                state.hide()
                actions.hideOnDiscord(book.id, !hiddenOnDiscord)
            }
        }
        if (continues) {
            ActionRow(R.drawable.ic_minus, "Remove from Continue listening", "Your place is kept", colors) {
                state.hide()
                actions.removeFromListening(book.id)
            }
        }
        HideRow(state, book, isHidden, colors, actions)
        if (!onItsPage) DownloadRow(book, colors, actions)
        RemoveRow(book, colors, actions)
    }
}

@Composable
private fun About(book: Listing, colors: SheetColors) {
    Row(Modifier.padding(horizontal = 12.dp), Arrangement.spacedBy(16.dp), Alignment.CenterVertically) {
        val quiet = colors.text.copy(alpha = 0.76f)
        BookCover(book.id, 14.dp, Modifier.size(96.dp))
        Column {
            Text(book.title, Type.rowTitle, color = colors.text, maxLines = 3)
            Text(book.author, Type.small, Modifier.padding(top = 4.dp), quiet, maxLines = 2)
            val detail = if (book.hasEpisodes) "Podcast" else spokenTime(book.lengthMs)
            Text("$detail · ${sourceShortLabel(book)}", Type.small, color = quiet)
        }
    }
    val about = aboutDownload(book)
    if (about != null) Text(about, Type.body, Modifier.padding(horizontal = 12.dp, vertical = 14.dp), colors.text)
}

@Composable
private fun PlayRow(state: SheetState, book: Listing, colors: SheetColors, actions: BookActions) {
    val download = book.download.takeIf { book.book == null }
    val absDownload = book.absDownload.takeIf { book.book == null }
    if (actions.opening == book.id) return ActionRow(R.drawable.ic_headphones, "Getting ready to play", null, colors) {}
    if (download is Download.Preparing || download is Download.Done || absDownload is AbsDownload.Done) return
    ActionRow(R.drawable.ic_headphones, "Play now", null, colors) {
        actions.play(book) { plays ->
            state.hide()
            if (plays) actions.showPlayer()
        }
    }
}

@Composable
private fun HideRow(state: SheetState, book: Listing, isHidden: Boolean?, colors: SheetColors, actions: BookActions) = when (isHidden) {
    null -> Unit
    true -> ActionRow(R.drawable.ic_plus, "Show in library", null, colors) {
        state.hide()
        actions.showAgain(book)
    }
    false -> ActionRow(R.drawable.ic_cancel, "Hide from library", "Find it later under Hidden", colors) {
        state.hide()
        actions.hide(book)
    }
}

@Composable
private fun DownloadRow(book: Listing, colors: SheetColors, actions: BookActions) {
    if (book.book != null) return
    if (book.absBook != null) {
        when (book.absDownload) {
            null, is AbsDownload.Failed -> ActionRow(R.drawable.ic_download, "Download", null, colors) { actions.download(book) }
            is AbsDownload.Paused -> ActionRow(R.drawable.ic_download, "Carry on downloading", null, colors) { actions.download(book) }
            is AbsDownload.Waiting, is AbsDownload.Running ->
                ActionRow(R.drawable.ic_pause, "Pause", null, colors) { actions.pauseDownload(book) }
            is AbsDownload.Done -> Unit
        }
        return
    }
    if (book.audible?.downloadable != true) return
    when (book.download) {
        null -> ActionRow(R.drawable.ic_download, "Download", null, colors) { actions.download(book) }
        is Download.Paused -> ActionRow(R.drawable.ic_download, "Carry on downloading", null, colors) { actions.download(book) }
        is Download.Waiting, is Download.Running ->
            ActionRow(R.drawable.ic_pause, "Pause", null, colors) { actions.pauseDownload(book) }
        is Download.Preparing, is Download.Done -> Unit
    }
}

@Composable
private fun RemoveRow(book: Listing, colors: SheetColors, actions: BookActions) {
    val (remove, note) = when {
        book.absBook != null && (book.book != null || book.absDownload != null) ->
            "Remove download" to "The book stays on your Audiobookshelf server"
        book.absBook != null -> return
        book.audible == null -> "Remove from library" to "Its files stay on your phone"
        book.book != null || book.download != null -> "Remove download" to "The book stays in your Audible library"
        else -> return
    }
    ActionRow(R.drawable.ic_delete, remove, note, colors) { actions.askToRemove(book.id) }
}

private fun aboutDownload(book: Listing): String? {
    val stopped = (book.download as? Download.Paused)?.problem
    val absFailed = (book.absDownload as? AbsDownload.Failed)?.message
    return when {
        book.audible?.downloadable == false -> "Audible doesn’t let this one be downloaded."
        stopped != null -> stopped.inWords()
        absFailed != null && book.book == null -> absFailed
        else -> null
    }
}
