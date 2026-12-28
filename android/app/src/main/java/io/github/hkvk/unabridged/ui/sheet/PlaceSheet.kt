package io.github.hkvk.unabridged.ui.sheet

import android.text.format.DateUtils
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.compose.currentStateAsState
import io.github.hkvk.unabridged.R
import io.github.hkvk.unabridged.account.asinOf
import io.github.hkvk.unabridged.audible.Elsewhere
import io.github.hkvk.unabridged.audible.Listening
import io.github.hkvk.unabridged.book.Book
import io.github.hkvk.unabridged.book.chapterIndexAt
import io.github.hkvk.unabridged.book.clockTime
import io.github.hkvk.unabridged.playback.Playback
import io.github.hkvk.unabridged.theme.Type
import io.github.hkvk.unabridged.ui.kit.Text
import kotlinx.coroutines.flow.first

/** Goes on from where another device left the open book, or asks when it was heard here too. The player offers the way back. Closed without an answer, it asks again when the app is next opened. */
@Composable
fun AskWhichPlace(state: SheetState, listening: Listening, playback: Playback, book: Book?) {
    val there = placeElsewhere(listening, book)
    val lifecycle by LocalLifecycleOwner.current.lifecycle.currentStateAsState()
    val inFront = lifecycle.isAtLeast(Lifecycle.State.RESUMED)
    LaunchedEffect(book?.id, there?.positionMs, inFront) {
        if (there == null || !inFront) return@LaunchedEffect
        val asin = book?.let { asinOf(it.id) }
        if (asin != null && playback.now.value?.playing != true) {
            listening.follow(asin)?.let { return@LaunchedEffect playback.jumpTo(it.positionMs) }
        }
        snapshotFlow { state.visible }.first { !it }
        state.show(Sheet.Place)
    }
}

@Composable
fun PlaceSheet(state: SheetState, playback: Playback, listening: Listening, book: Book, colors: SheetColors) {
    val there = placeElsewhere(listening, book)
    if (there == null) LaunchedEffect(Unit) { state.hide() }
    // The words stay while the sheet slides away with the answer.
    val asked = remember { there } ?: return
    val asin = asinOf(book.id) ?: return
    SheetHost(state, "Heard on another device", colors) {
        val message = remember { whereElse(book, asked.positionMs, playback.positionMs) }
        Text(message, Type.body, Modifier.padding(start = 12.dp, end = 12.dp, bottom = 14.dp), colors.text)
        val heard = remember { asked.heardAt?.let { "Heard there " + DateUtils.getRelativeTimeSpanString(it).toString().replaceFirstChar(Char::lowercase) } }
        ActionRow(R.drawable.ic_next, "Go there", heard, colors) {
            state.hide()
            listening.goThere(asin)?.let { playback.jumpTo(it.positionMs) }
        }
        ActionRow(R.drawable.ic_tick, "Stay here", "Your other devices will follow", colors) {
            state.hide()
            listening.stay(asin, playback.positionMs)
        }
    }
}

@Composable
private fun placeElsewhere(listening: Listening, book: Book?): Elsewhere? {
    val elsewhere by listening.elsewhere.collectAsStateWithLifecycle()
    return book?.let { elsewhere[asinOf(it.id)] }
}

fun whereElse(book: Book, thereMs: Long, hereMs: Long): String {
    val chapter = book.chapters[book.chapterIndexAt(thereMs)]
    val place = "in ${chapter.title} at ${clockTime(thereMs - chapter.startMs)}"
    return if (thereMs > hereMs) "You’re further along on another device, $place." else "On another device, you were $place."
}
