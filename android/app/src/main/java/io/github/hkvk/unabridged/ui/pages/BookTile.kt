package io.github.hkvk.unabridged.ui.pages

import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.border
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
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.toggleableState
import androidx.compose.ui.state.ToggleableState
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
import io.github.hkvk.unabridged.ui.Selecting
import io.github.hkvk.unabridged.ui.kit.BookCover
import io.github.hkvk.unabridged.ui.kit.Icon
import io.github.hkvk.unabridged.ui.kit.SoftOut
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
    selecting: Selecting? = null,
) {
    val picking = selecting?.takeIf { it.on }
    CoverTile(
        book.id, book.title, note, { if (picking == null) actions.open(book) else picking.toggle(book.id) }, modifier,
        onLongClick = if (picking == null) ({ actions.showMore(book) }) else null,
        source = if (showSourceBadge) book.source else null,
        downloaded = book.isDownloaded,
        picked = picking?.has(book.id),
    )
}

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
    /** Whether it is picked, or null while books aren't being picked. */
    picked: Boolean? = null,
) = Column(modifier.pressable(role = roleOf(picked), onLongClick = onLongClick, onClick = onClick).ticked(picked)) {
    Box(Modifier.fillMaxWidth()) {
        val scale by animateFloatAsState(if (picked == true) 0.94f else 1f, tween(160, easing = SoftOut), label = "picked")
        BookCover(id, 16.dp, Modifier.fillMaxWidth().aspectRatio(1f).graphicsLayer { scaleX = scale; scaleY = scale })
        if (source != null && picked == null) {
            SourceBadge(
                source,
                Modifier.align(Alignment.TopEnd).padding(8.dp),
            )
        }
        if (picked != null) {
            PickCircle(picked, Color(0x40000000), Color.White, Modifier.align(Alignment.BottomEnd).padding(10.dp))
        } else if (downloaded) {
            DownloadedBadge(
                Modifier.align(Alignment.BottomEnd).padding(8.dp),
            )
        }
    }
    Text(title, Type.bookTitle, Modifier.padding(top = 8.dp), maxLines = 1)
    Text(note, Type.caption, color = LocalPageColors.current.soft, maxLines = 1)
}

private fun roleOf(picked: Boolean?) = if (picked == null) Role.Button else Role.Checkbox

private fun Modifier.ticked(picked: Boolean?) = if (picked == null) this else semantics { toggleableState = ToggleableState(picked) }

/** Shows whether a book is picked. [fill] and [edge] are for one that isn't. */
@Composable
private fun PickCircle(picked: Boolean, fill: Color, edge: Color, modifier: Modifier = Modifier) {
    val colors = LocalPageColors.current
    Box(
        modifier.size(22.dp)
            .background(if (picked) colors.accent else fill, CircleShape)
            .border(1.5.dp, if (picked) colors.accent else edge, CircleShape),
        Alignment.Center,
    ) {
        if (picked) Icon(R.drawable.ic_tick, colors.page, 13.dp)
    }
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
    selecting: Selecting? = null,
) {
    val picking = selecting?.takeIf { it.on }
    val label = if (showSource) sourceShortLabel(book) else null
    val fullNote = listOfNotNull(note, label).joinToString(" · ").ifBlank { null }
    CoverRow(
        book.id, book.title, book.author, { if (picking == null) actions.open(book) else picking.toggle(book.id) }, modifier, fullNote,
        downloaded = book.isDownloaded,
        picked = picking?.has(book.id),
        onLongClick = if (picking == null) ({ actions.showMore(book) }) else null,
    )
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
    /** Whether it is picked, or null while books aren't being picked. */
    picked: Boolean? = null,
    onLongClick: (() -> Unit)? = null,
) = Row(
    modifier.fillMaxWidth().pressable(role = roleOf(picked), pressedScale = 0.98f, onLongClick = onLongClick, onClick = onClick).ticked(picked).padding(horizontal = 20.dp, vertical = 7.dp),
    Arrangement.spacedBy(14.dp),
    Alignment.CenterVertically,
) {
    BookCover(id, 12.dp, Modifier.size(64.dp))
    Column(Modifier.weight(1f)) {
        Text(title, Type.rowTitle, maxLines = 2)
        Text(author, Type.small, color = LocalPageColors.current.soft, maxLines = 1)
        if (note != null) Text(note, Type.caption, color = LocalPageColors.current.soft, maxLines = 1)
    }
    if (picked != null) {
        PickCircle(picked, Color.Transparent, LocalPageColors.current.soft)
    } else if (downloaded) {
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
