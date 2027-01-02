package io.github.hkvk.unabridged.ui.sheet

import androidx.annotation.DrawableRes
import androidx.compose.runtime.Composable
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.platform.LocalHapticFeedback
import io.github.hkvk.unabridged.R

/** Asked before anything that can't be taken back. [note] says what is lost and what stays. */
class Question(
    val title: String,
    val yes: String,
    val note: String,
    val no: String = "Keep it",
    @param:DrawableRes val icon: Int = R.drawable.ic_delete,
    val onYes: () -> Unit,
)

@Composable
fun QuestionSheet(state: SheetState, question: Question, colors: SheetColors) = SheetHost(state, question.title, colors) {
    val haptics = LocalHapticFeedback.current
    ActionRow(question.icon, question.yes, question.note, colors) {
        if (!state.isUp) return@ActionRow
        haptics.performHapticFeedback(HapticFeedbackType.Confirm)
        state.hide()
        question.onYes()
    }
    ActionRow(R.drawable.ic_cancel, question.no, null, colors) { state.hide() }
}

fun removeDownload(title: String, arrived: Boolean, fromAbs: Boolean = false, onYes: () -> Unit) = Question(
    "Remove this download?", "Remove download",
    if (fromAbs) {
        if (arrived) "$title stays on your Audiobookshelf server, with your place and bookmarks"
        else "What has arrived so far is deleted. $title stays on your Audiobookshelf server."
    } else {
        if (arrived) "$title stays in your Audible library, with your place and bookmarks"
        else "What has arrived so far is deleted. $title stays in your Audible library."
    },
    onYes = onYes,
)

fun removeDownloads(count: Int, onYes: () -> Unit) = Question(
    if (count == 1) "Remove this download?" else "Remove $count downloads?", if (count == 1) "Remove download" else "Remove $count downloads",
    "The books stay in your library, with your places and bookmarks", "Keep them", onYes = onYes,
)

fun removeAllDownloads(onYes: () -> Unit) = Question(
    "Remove all downloads?", "Remove all", "The books stay in your library, with your places and bookmarks", "Keep them", onYes = onYes,
)

fun removeFromLibrary(title: String, onYes: () -> Unit) = Question(
    "Remove from library?", "Remove $title",
    "Your place, bookmarks and its read along text are deleted. The audio files stay on your phone.",
    onYes = onYes,
)

fun markFinished(title: String, percent: Int, onYes: () -> Unit) = Question(
    "Mark as finished?", "Mark as finished", "You’re $percent% through $title. You’d lose your place in it.", "Keep my place", R.drawable.ic_tick, onYes,
)

fun deleteSpeech(name: String, megabytes: Long, onYes: () -> Unit) = Question(
    "Delete $name?", "Delete", "Frees $megabytes MB. The text it wrote stays, and you can download it again.", onYes = onYes,
)

fun retranscribeBook(title: String, onYes: () -> Unit) = Question(
    "Re-transcribe whole book?",
    "Re-transcribe book",
    "Clears all saved read along text${if (title.isBlank()) "" else " for $title"} and starts fresh from where you are.",
    "Keep text",
    R.drawable.ic_delete,
    onYes,
)

fun signOut(hasAbs: Boolean = false, onYes: () -> Unit) = Question(
    "Sign out of Audible?", "Sign out",
    if (hasAbs) "Your Audible books leave this app. Audiobookshelf books and files you added yourself stay."
    else "Your Audible books leave this app. Books you added yourself stay.",
    "Stay signed in", R.drawable.ic_account, onYes,
)

fun signOutAbs(host: String, onYes: () -> Unit) = Question(
    "Sign out of Audiobookshelf?", "Sign out", "Books from $host leave this app. Your Audible books and local files stay.", "Stay signed in", R.drawable.ic_audiobookshelf, onYes,
)

fun disconnectTracker(name: String, onYes: () -> Unit) = Question(
    "Disconnect $name?", "Disconnect", "It no longer hears what you listen to. What is already there stays.", "Stay connected", R.drawable.ic_logout, onYes,
)

fun oneBook(folder: String, count: Int, onYes: () -> Unit) = Question(
    "Are these one book?", "Combine into one",
    "$count books were added${if (folder.isEmpty()) "" else " from “$folder”"}. Together they play one after another, by name.",
    "Keep $count books", R.drawable.ic_library, onYes,
)

fun removeFont(name: String, onYes: () -> Unit) = Question(
    "Remove this font?", "Remove $name", "Read along goes back to Literata if it uses this font. The file you added it from stays.", onYes = onYes,
)
