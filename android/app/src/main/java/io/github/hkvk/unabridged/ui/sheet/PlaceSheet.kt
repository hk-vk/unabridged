package io.github.hkvk.unabridged.ui.sheet

import android.text.format.DateUtils
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.compose.currentStateAsState
import io.github.hkvk.unabridged.R
import io.github.hkvk.unabridged.account.AbsBooks
import io.github.hkvk.unabridged.account.asinOf
import io.github.hkvk.unabridged.audible.Elsewhere
import io.github.hkvk.unabridged.audible.Listening
import io.github.hkvk.unabridged.audiobookshelf.isAbsBookId
import io.github.hkvk.unabridged.book.Book
import io.github.hkvk.unabridged.book.chapterIndexAt
import io.github.hkvk.unabridged.book.clockTime
import io.github.hkvk.unabridged.playback.Playback
import io.github.hkvk.unabridged.theme.Type
import io.github.hkvk.unabridged.ui.kit.Text
import kotlinx.coroutines.flow.first

/** Goes on from where another device left the open book, or asks when it was heard here too. */
@Composable
fun AskWhichPlace(state: SheetState, listening: Listening, absBooks: AbsBooks, playback: Playback, book: Book?) {
    val there = placeElsewhere(listening, absBooks, book)
    val lifecycle by LocalLifecycleOwner.current.lifecycle.currentStateAsState()
    val inFront = lifecycle.isAtLeast(Lifecycle.State.RESUMED)
    var dismissedBook by remember(inFront) { mutableStateOf<String?>(null) }
    LaunchedEffect(book?.id, there?.positionMs, inFront) {
        val currentBook = book ?: return@LaunchedEffect
        if (there == null || !inFront) return@LaunchedEffect
        val asin = asinOf(currentBook.id)
        if (playback.now.value?.playing != true) {
            if (asin != null) {
                listening.follow(asin)?.let { return@LaunchedEffect playback.jumpTo(it.positionMs) }
            } else if (isAbsBookId(currentBook.id)) {
                absBooks.follow(currentBook.id)?.let { return@LaunchedEffect playback.jumpTo(it.positionMs) }
            }
        }
        if ((state.sheet == Sheet.Place && state.visible) || dismissedBook == currentBook.id) return@LaunchedEffect
        snapshotFlow { state.visible }.first { !it }
        state.show(Sheet.Place)
        snapshotFlow { state.visible }.first { it }
        snapshotFlow { state.visible }.first { !it }
        val stillThere = (asin != null && asin in listening.elsewhere.value) ||
            (isAbsBookId(currentBook.id) && currentBook.id in absBooks.elsewhere.value)
        if (stillThere) dismissedBook = currentBook.id
    }
}

@Composable
fun PlaceSheet(state: SheetState, playback: Playback, listening: Listening, absBooks: AbsBooks, book: Book, colors: SheetColors) {
    val there = placeElsewhere(listening, absBooks, book)
    if (there == null) LaunchedEffect(Unit) { state.hide() }
    var kept by remember(book.id) { mutableStateOf(there) }
    if (there != null) kept = there
    val asked = kept ?: return
    val asin = asinOf(book.id)
    val isAbs = isAbsBookId(book.id)
    if (asin == null && !isAbs) return
    SheetHost(state, "Heard on another device", colors) {
        val message = remember(book.id, asked.positionMs) { whereElse(book, asked.positionMs, playback.positionMs) }
        Text(message, Type.body, Modifier.padding(start = 12.dp, end = 12.dp, bottom = 14.dp), colors.text)
        val heard = remember(asked.heardAt) { asked.heardAt?.let { "Heard there " + DateUtils.getRelativeTimeSpanString(it).toString().replaceFirstChar(Char::lowercase) } }
        ActionRow(R.drawable.ic_next, "Go there", heard, colors) {
            state.hide()
            if (asin != null) listening.goThere(asin)?.let { playback.jumpTo(it.positionMs) }
            else absBooks.goThere(book.id)?.let { playback.jumpTo(it.positionMs) }
        }
        ActionRow(R.drawable.ic_tick, "Stay here", "Your other devices will follow", colors) {
            state.hide()
            if (asin != null) listening.stay(asin, playback.positionMs)
            else absBooks.stay(book.id, playback.positionMs, book.durationMs)
        }
    }
}

@Composable
private fun placeElsewhere(listening: Listening, absBooks: AbsBooks, book: Book?): Elsewhere? {
    val audibleElsewhere by listening.elsewhere.collectAsStateWithLifecycle()
    val absElsewhere by absBooks.elsewhere.collectAsStateWithLifecycle()
    return book?.let { b ->
        asinOf(b.id)?.let(audibleElsewhere::get) ?: absElsewhere[b.id]
    }
}

fun whereElse(book: Book, thereMs: Long, hereMs: Long): String {
    val chapter = book.chapters[book.chapterIndexAt(thereMs)]
    val place = "in ${chapter.title} at ${clockTime(thereMs - chapter.startMs)}"
    return if (thereMs > hereMs) "You’re further along on another device, $place." else "On another device, you were $place."
}
