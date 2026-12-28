package io.github.hkvk.unabridged.ui.sheet

import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.ui.platform.LocalContext
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.github.hkvk.unabridged.R
import io.github.hkvk.unabridged.app
import io.github.hkvk.unabridged.book.Book
import io.github.hkvk.unabridged.book.clockTime
import io.github.hkvk.unabridged.playback.Playback
import io.github.hkvk.unabridged.playback.SLEEP_MINUTES
import io.github.hkvk.unabridged.playback.SPEEDS
import io.github.hkvk.unabridged.playback.SPEEDS_FROM
import io.github.hkvk.unabridged.playback.SPEEDS_TO
import io.github.hkvk.unabridged.playback.Sleep
import io.github.hkvk.unabridged.playback.speedName
import io.github.hkvk.unabridged.playback.steppedSpeed
import kotlinx.coroutines.delay

private val sleepLabels = listOf("15 min", "30 min", "45 min", "1 hour", "Chapter", "Off")
private const val CHAPTER = 4
private const val OFF = 5

@Composable
fun SpeedSheet(state: SheetState, playback: Playback, colors: SheetColors) {
    val speed by LocalContext.current.app.settings.speed.collectAsStateWithLifecycle()
    SheetHost(state, "Speed", colors) {
        Stepper(
            speedName(speed), colors, "Slower", "Faster",
            onLess = if (speed > SPEEDS_FROM) ({ playback.setSpeed(steppedSpeed(speed, quicker = false)) }) else null,
            onMore = if (speed < SPEEDS_TO) ({ playback.setSpeed(steppedSpeed(speed, quicker = true)) }) else null,
        )
        Tiles(SPEEDS.map(::speedName), SPEEDS.indexOf(speed), colors) {
            playback.setSpeed(SPEEDS[it])
            state.hide()
        }
    }
}

@Composable
fun SleepSheet(state: SheetState, playback: Playback, colors: SheetColors, onStarted: () -> Unit) {
    val sleep by playback.sleep.state.collectAsStateWithLifecycle()
    val left by produceState("", sleep) {
        while (sleep is Sleep.Countdown) {
            value = clockTime(playback.sleep.leftMs() ?: 0) + " left"
            delay(250)
        }
        value = ""
    }
    val chosen = when (sleep) {
        Sleep.Off -> OFF
        is Sleep.EndOfChapter -> CHAPTER
        is Sleep.Countdown -> -1
    }
    SheetHost(state, "Sleep timer", colors, note = left) {
        (sleep as? Sleep.EndOfChapter)?.let { chapters ->
            val now by playback.now.collectAsStateWithLifecycle()
            val most = now?.let { it.book.chapters.size - it.chapterIndex } ?: 1
            Stepper(
                if (chapters.left == 1) "After this chapter" else "After ${chapters.left} chapters", colors, "One chapter less", "One chapter more",
                onLess = if (chapters.left > 1) ({ playback.sleep.startEndOfChapter(chapters.left - 1) }) else null,
                onMore = if (chapters.left < most) ({ playback.sleep.startEndOfChapter(chapters.left + 1) }) else null,
            )
        }
        Tiles(sleepLabels, chosen, colors) {
            when (it) {
                OFF -> playback.sleep.turnOff()
                CHAPTER -> playback.sleep.startEndOfChapter()
                else -> playback.sleep.startMinutes(SLEEP_MINUTES[it])
            }
            // The number of chapters can be chosen next.
            if (it != CHAPTER) state.hide()
            if (it != OFF) onStarted()
        }
    }
}

@Composable
fun MoreSheet(
    state: SheetState,
    book: Book,
    colors: SheetColors,
    isDownload: Boolean,
    /** Null where the player has no room for the words. */
    onReadAlong: (() -> Unit)?,
    onAddBookmark: () -> Unit,
    isFinished: Boolean,
    onFinished: (Boolean) -> Unit,
    /** Null when there is nothing of the book to remove. */
    onRemoved: (() -> Unit)?,
) =
    SheetHost(state, "More", colors) {
        if (onReadAlong != null) ActionRow(R.drawable.ic_read_along, "Read along", null, colors, onReadAlong)
        ActionRow(R.drawable.ic_bookmark_add, "Add bookmark", null, colors, onAddBookmark)
        ActionRow(R.drawable.ic_bookmark, "Bookmarks", null, colors) { state.show(Sheet.Bookmarks) }
        FinishedRow(isFinished, colors) {
            state.hide()
            onFinished(it)
        }
        if (onRemoved == null) return@SheetHost
        val (remove, note) = if (isDownload) "Remove download" to "The book stays in your Audible library"
        else "Remove from library" to "${book.title} stays on your phone"
        ActionRow(R.drawable.ic_delete, remove, note, colors) {
            state.hide()
            onRemoved()
        }
    }

/** Marks a book finished, or takes the mark back. */
@Composable
fun FinishedRow(isFinished: Boolean, colors: SheetColors, onMark: (Boolean) -> Unit) =
    if (isFinished) ActionRow(R.drawable.ic_cancel, "Mark as unfinished", "Starts from the beginning next time", colors) { onMark(false) }
    else ActionRow(R.drawable.ic_tick, "Mark as finished", null, colors) { onMark(true) }

@Composable
fun LiveUpdatesOffSheet(state: SheetState, colors: SheetColors, onOpenSettings: () -> Unit) =
    SheetHost(state, "Sleep timer is on", colors) {
        ActionRow(R.drawable.ic_moon, "Turn on live updates", "They are off, so the time left won’t show in the status bar", colors) {
            state.hide()
            onOpenSettings()
        }
    }

@Composable
fun AddBooksSheet(state: SheetState, colors: SheetColors, onFiles: () -> Unit, onFolder: () -> Unit) =
    SheetHost(state, "Add books", colors) {
        ActionRow(R.drawable.ic_headphones, "Choose files", "M4B, M4A, MP3 and other audio", colors) {
            state.hide()
            onFiles()
        }
        ActionRow(R.drawable.ic_folder, "Choose a folder", null, colors) {
            state.hide()
            onFolder()
        }
    }
