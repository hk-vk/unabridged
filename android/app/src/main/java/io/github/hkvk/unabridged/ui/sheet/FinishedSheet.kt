package io.github.hkvk.unabridged.ui.sheet

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import io.github.hkvk.unabridged.R
import io.github.hkvk.unabridged.book.Listing
import io.github.hkvk.unabridged.book.percent
import io.github.hkvk.unabridged.book.spokenTime
import io.github.hkvk.unabridged.book.timeLeft
import io.github.hkvk.unabridged.theme.Type
import io.github.hkvk.unabridged.ui.kit.BookCover
import io.github.hkvk.unabridged.ui.kit.Text
import io.github.hkvk.unabridged.ui.kit.pressable
import kotlin.math.roundToLong

/** What comes up when a book ends, with books to go on to. */
@Composable
fun FinishedSheet(
    state: SheetState,
    book: Listing,
    next: List<Listing>,
    speed: Float,
    /** The id of the book that is being fetched to play. */
    opening: String?,
    colors: SheetColors,
    onPlay: (Listing) -> Unit,
    onLibrary: () -> Unit,
) = SheetHost(state, "Finished", colors) {
    val quiet = colors.text.copy(alpha = 0.76f)
    Column(Modifier.verticalScroll(rememberScrollState())) {
        Row(Modifier.padding(start = 12.dp, end = 12.dp, bottom = 8.dp), Arrangement.spacedBy(16.dp), Alignment.CenterVertically) {
            BookCover(book.id, 14.dp, Modifier.size(96.dp))
            Column {
                Text(book.title, Type.rowTitle, color = colors.text, maxLines = 3)
                Text(book.author, Type.small, Modifier.padding(top = 4.dp), quiet, maxLines = 2)
                Text("Marked as finished", Type.small, color = quiet)
            }
        }
        ActionRow(R.drawable.ic_headphones, "Listen again", if (opening == book.id) GETTING_READY else "From the beginning", colors) { onPlay(book) }
        ActionRow(R.drawable.ic_library, "Back to library", "Choose another book", colors, onLibrary)
        if (next.isEmpty()) return@Column
        Text("Up next from your library", Type.section, Modifier.padding(start = 12.dp, top = 18.dp, bottom = 6.dp).semantics { heading() }, colors.text)
        next.forEach { NextBook(it, speed, opening == it.id, colors) { onPlay(it) } }
    }
}

private const val GETTING_READY = "Getting ready to play"

@Composable
private fun NextBook(book: Listing, speed: Float, opening: Boolean, colors: SheetColors, onPlay: () -> Unit) = Row(
    Modifier.fillMaxWidth().pressable(pressedScale = 0.98f, onClick = onPlay).padding(horizontal = 12.dp, vertical = 7.dp),
    Arrangement.spacedBy(14.dp),
    Alignment.CenterVertically,
) {
    BookCover(book.id, 10.dp, Modifier.size(52.dp))
    Column {
        Text(book.title, Type.rowTitle, color = colors.text, maxLines = 1)
        val note = when {
            opening -> GETTING_READY
            book.inProgress -> "${percent(book.positionMs, book.lengthMs)}, ${timeLeft(book.positionMs, book.lengthMs, speed)}"
            else -> "Not started, ${spokenTime((book.lengthMs / speed).roundToLong())}"
        }
        Text(note, Type.small, color = colors.text.copy(alpha = 0.76f), maxLines = 1)
    }
}
