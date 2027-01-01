package io.github.hkvk.unabridged.ui.pages

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import io.github.hkvk.unabridged.R
import io.github.hkvk.unabridged.book.BookSource
import io.github.hkvk.unabridged.book.Listing
import io.github.hkvk.unabridged.book.percent
import io.github.hkvk.unabridged.book.spokenTime
import io.github.hkvk.unabridged.book.timeLeft
import io.github.hkvk.unabridged.theme.LocalPageColors
import io.github.hkvk.unabridged.theme.Type
import io.github.hkvk.unabridged.ui.BookActions
import io.github.hkvk.unabridged.ui.kit.BookCover
import io.github.hkvk.unabridged.ui.kit.Icon
import io.github.hkvk.unabridged.ui.kit.Text
import io.github.hkvk.unabridged.ui.kit.pressable
import kotlin.math.roundToLong

@Composable
fun BookTile(
    book: Listing,
    note: String,
    actions: BookActions,
    modifier: Modifier = Modifier,
    showSourceBadge: Boolean = false,
) = CoverTile(
    book.id, book.title, note, { actions.open(book) }, modifier,
    onLongClick = { actions.showMore(book) },
    source = if (showSourceBadge) book.source else null,
    downloaded = book.isDownloaded,
)

@Composable
fun CoverTile(
    id: String,
    title: String,
    note: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    onLongClick: (() -> Unit)? = null,
    source: BookSource? = null,
    downloaded: Boolean = false,
) = Column(modifier.pressable(onLongClick = onLongClick, onClick = onClick)) {
    Box(Modifier.fillMaxWidth()) {
        BookCover(id, 16.dp, Modifier.fillMaxWidth().aspectRatio(1f))
        if (source != null) {
            SourceBadge(
                source,
                Modifier.align(Alignment.TopEnd).padding(8.dp),
            )
        }
        if (downloaded) {
            DownloadedBadge(
                Modifier.align(Alignment.BottomEnd).padding(8.dp),
            )
        }
    }
    Text(title, Type.bookTitle, Modifier.padding(top = 8.dp), maxLines = 1)
    Text(note, Type.caption, color = LocalPageColors.current.soft, maxLines = 1)
}

@Composable
private fun DownloadedBadge(modifier: Modifier = Modifier) = Box(
    modifier.size(24.dp).background(Color(0xA616141C), CircleShape).semantics { contentDescription = "Downloaded" },
    Alignment.Center,
) {
    Icon(R.drawable.ic_tick, Color.White, 13.dp)
}

@Composable
private fun SourceBadge(source: BookSource, modifier: Modifier = Modifier) {
    val icon = when (source) {
        BookSource.Audiobookshelf -> R.drawable.ic_audiobookshelf
        BookSource.Local -> R.drawable.ic_folder
        BookSource.Audible -> R.drawable.ic_headphones
    }
    Box(
        modifier.size(24.dp).background(Color(0xA616141C), CircleShape),
        Alignment.Center,
    ) {
        Icon(icon, Color.White, 13.dp)
    }
}

@Composable
fun BookRow(
    book: Listing,
    actions: BookActions,
    modifier: Modifier = Modifier,
    note: String? = null,
    showSource: Boolean = false,
) {
    val label = if (showSource) sourceShortLabel(book) else null
    val fullNote = listOfNotNull(note, label).joinToString(" · ").ifBlank { null }
    CoverRow(book.id, book.title, book.author, { actions.open(book) }, modifier, fullNote, downloaded = book.isDownloaded) { actions.showMore(book) }
}

/** Short label naming where a book lives. */
fun sourceShortLabel(book: Listing): String = when (book.source) {
    BookSource.Audible -> "Audible"
    BookSource.Audiobookshelf -> "Audiobookshelf"
    BookSource.Local -> "Your files"
}

@Composable
fun CoverRow(
    id: String,
    title: String,
    author: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    note: String? = null,
    downloaded: Boolean = false,
    onLongClick: (() -> Unit)? = null,
) = Row(
    modifier.fillMaxWidth().pressable(pressedScale = 0.98f, onLongClick = onLongClick, onClick = onClick).padding(horizontal = 20.dp, vertical = 7.dp),
    Arrangement.spacedBy(14.dp),
    Alignment.CenterVertically,
) {
    BookCover(id, 12.dp, Modifier.size(64.dp))
    Column(Modifier.weight(1f)) {
        Text(title, Type.rowTitle, maxLines = 2)
        Text(author, Type.small, color = LocalPageColors.current.soft, maxLines = 1)
        if (note != null) Text(note, Type.caption, color = LocalPageColors.current.soft, maxLines = 1)
    }
    if (downloaded) {
        Icon(R.drawable.ic_tick, LocalPageColors.current.soft, 16.dp, Modifier.semantics { contentDescription = "Downloaded" })
    }
}

/** "44%, 6 hr 12 min left", or the length of a book not started. */
fun progressNote(book: Listing, speed: Float): String = when {
    book.hasEpisodes -> "Podcast"
    book.book == null && book.download != null -> downloadNote(book.download)
    book.book == null && book.absDownload != null -> absDownloadNote(book.absDownload)
    book.finished -> "Finished"
    !book.inProgress -> spokenTime((book.lengthMs / speed).roundToLong())
    else -> "${percent(book.positionMs, book.lengthMs)}, ${timeLeft(book.positionMs, book.lengthMs, speed)}"
}
