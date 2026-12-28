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
import io.github.hkvk.unabridged.book.Book
import io.github.hkvk.unabridged.book.Place
import io.github.hkvk.unabridged.book.percentAt
import io.github.hkvk.unabridged.book.spokenTime
import io.github.hkvk.unabridged.book.timeLeftAt
import io.github.hkvk.unabridged.theme.LocalPageColors
import io.github.hkvk.unabridged.theme.Type
import io.github.hkvk.unabridged.ui.kit.BookCover
import io.github.hkvk.unabridged.ui.kit.Text
import io.github.hkvk.unabridged.ui.kit.pressable
import kotlin.math.roundToLong

@Composable
fun BookTile(book: Book, note: String, onClick: () -> Unit, modifier: Modifier = Modifier) =
    Column(modifier.pressable(onClick = onClick)) {
        BookCover(book, 16.dp, Modifier.fillMaxWidth().aspectRatio(1f))
        Text(book.title, Type.bookTitle, Modifier.padding(top = 8.dp), maxLines = 1)
        Text(note, Type.caption, color = LocalPageColors.current.soft, maxLines = 1)
    }

@Composable
fun BookRow(book: Book, onClick: () -> Unit) = Row(
    Modifier.fillMaxWidth().pressable(pressedScale = 0.98f, onClick = onClick).padding(horizontal = 20.dp, vertical = 7.dp),
    Arrangement.spacedBy(14.dp),
    Alignment.CenterVertically,
) {
    BookCover(book, 12.dp, Modifier.size(64.dp))
    Column {
        Text(book.title, Type.rowTitle, maxLines = 2)
        Text(book.author, Type.small, color = LocalPageColors.current.soft, maxLines = 1)
    }
}

/** "44%, 6 hr 12 min left", or the length of a book not started. */
fun progressNote(book: Book, place: Place?, speed: Float): String = when {
    place == null -> spokenTime((book.durationMs / speed).roundToLong())
    place.finished -> "Finished"
    else -> "${book.percentAt(place.positionMs)}, ${book.timeLeftAt(place.positionMs, speed)}"
}
