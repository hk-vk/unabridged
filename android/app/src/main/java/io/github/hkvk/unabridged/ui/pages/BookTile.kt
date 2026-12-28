package io.github.hkvk.unabridged.ui.pages

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import io.github.hkvk.unabridged.book.Listing
import io.github.hkvk.unabridged.book.percent
import io.github.hkvk.unabridged.book.spokenTime
import io.github.hkvk.unabridged.book.timeLeft
import io.github.hkvk.unabridged.theme.LocalPageColors
import io.github.hkvk.unabridged.theme.Type
import io.github.hkvk.unabridged.ui.kit.BookCover
import io.github.hkvk.unabridged.ui.kit.Text
import io.github.hkvk.unabridged.ui.kit.pressable
import kotlin.math.roundToLong

@Composable
fun BookTile(book: Listing, note: String, onClick: () -> Unit, modifier: Modifier = Modifier) =
    Column(modifier.pressable(onClick = onClick)) {
        BookCover(book.id, 16.dp, Modifier.fillMaxWidth().aspectRatio(1f))
        Text(book.title, Type.bookTitle, Modifier.padding(top = 8.dp), maxLines = 1)
        Text(note, Type.caption, color = LocalPageColors.current.soft, maxLines = 1)
    }

@Composable
fun BookRow(book: Listing, onClick: () -> Unit, modifier: Modifier = Modifier, note: String? = null) = Row(
    modifier.fillMaxWidth().pressable(pressedScale = 0.98f, onClick = onClick).padding(horizontal = 20.dp, vertical = 7.dp),
    Arrangement.spacedBy(14.dp),
    Alignment.CenterVertically,
) {
    BookCover(book.id, 12.dp, Modifier.size(64.dp))
    Column {
        Text(book.title, Type.rowTitle, maxLines = 2)
        Text(book.author, Type.small, color = LocalPageColors.current.soft, maxLines = 1)
        if (note != null) Text(note, Type.caption, color = LocalPageColors.current.soft, maxLines = 1)
    }
}

/** "44%, 6 hr 12 min left", or the length of a book not started. */
fun progressNote(book: Listing, speed: Float): String = when {
    book.book == null -> downloadNote(book.download)
    book.finished -> "Finished"
    !book.inProgress -> spokenTime((book.lengthMs / speed).roundToLong())
    else -> "${percent(book.positionMs, book.lengthMs)}, ${timeLeft(book.positionMs, book.lengthMs, speed)}"
}
