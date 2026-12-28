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
import io.github.hkvk.unabridged.playback.Sleep
import io.github.hkvk.unabridged.playback.Speed
import io.github.hkvk.unabridged.playback.speedName
import kotlinx.coroutines.delay

private val sleepLabels = listOf("15 min", "30 min", "45 min", "1 hour", "Chapter", "Off")
private const val CHAPTER = 4
private const val OFF = 5

@Composable
fun SpeedSheet(state: SheetState, playback: Playback, colors: SheetColors) {
    val speed by LocalContext.current.app.settings.speed.collectAsStateWithLifecycle()
    SheetHost(state, "Speed", colors) {
        Tiles(Speed.entries.map { speedName(it.value) }, Speed.of(speed).ordinal, colors) {
            playback.setSpeed(Speed.entries[it].value)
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
        Sleep.EndOfChapter -> CHAPTER
        is Sleep.Countdown -> -1
    }
    SheetHost(state, "Sleep timer", colors, note = left) {
        Tiles(sleepLabels, chosen, colors) {
            when (it) {
                OFF -> playback.sleep.turnOff()
                CHAPTER -> playback.sleep.startEndOfChapter()
                else -> playback.sleep.startMinutes(SLEEP_MINUTES[it])
            }
            state.hide()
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
        if (onReadAlong != null) ActionRow(R.drawable.ic_chapters, "Read along", "Or scroll down in the player", colors, onReadAlong)
        ActionRow(R.drawable.ic_bookmark_add, "Add bookmark", "Saves this moment on this phone", colors, onAddBookmark)
        ActionRow(R.drawable.ic_bookmark, "Bookmarks", "The moments you saved", colors) { state.show(Sheet.Bookmarks) }
        FinishedRow(isFinished, "Takes it off Continue listening", colors) {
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
fun FinishedRow(isFinished: Boolean, note: String, colors: SheetColors, onMark: (Boolean) -> Unit) =
    if (isFinished) ActionRow(R.drawable.ic_cancel, "Mark as unfinished", "Starts from the beginning next time", colors) { onMark(false) }
    else ActionRow(R.drawable.ic_tick, "Mark as finished", note, colors) { onMark(true) }

@Composable
fun LiveUpdatesOffSheet(state: SheetState, colors: SheetColors, onOpenSettings: () -> Unit) =
    SheetHost(state, "Sleep timer is on", colors) {
        ActionRow(R.drawable.ic_moon, "Turn on live updates", "They are off, so the time left won't show in the status bar", colors) {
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
        ActionRow(R.drawable.ic_folder, "Choose a folder", "Adds every audiobook inside it", colors) {
            state.hide()
            onFolder()
        }
    }
