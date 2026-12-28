package io.github.hkvk.unabridged.ui.readalong

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.dp
import io.github.hkvk.unabridged.audible.Download
import io.github.hkvk.unabridged.readalong.ReadAlongState
import io.github.hkvk.unabridged.readalong.ReadAlongs
import io.github.hkvk.unabridged.readalong.engine.ModelProblem
import io.github.hkvk.unabridged.readalong.engine.ModelState
import io.github.hkvk.unabridged.readalong.engine.Rest
import io.github.hkvk.unabridged.theme.BookColors
import io.github.hkvk.unabridged.theme.Type
import io.github.hkvk.unabridged.ui.kit.Text
import io.github.hkvk.unabridged.ui.kit.pressable

/** What stands in the text's place while there is none, and how to get it. */
@Composable
fun Offer(state: ReadAlongState, readAlongs: ReadAlongs, colors: BookColors, onLanguage: () -> Unit, modifier: Modifier = Modifier) =
    Column(modifier.fillMaxWidth(), Arrangement.spacedBy(14.dp)) {
        when (state) {
            is ReadAlongState.NeedsBook -> NeedsBook(state.download, colors, readAlongs::downloadBook)
            is ReadAlongState.NeedsSpeech -> NeedsSpeech(state, readAlongs, colors, onLanguage)
            is ReadAlongState.Reading -> Words(whyNoText(state.rest), "", colors)
            ReadAlongState.Failed -> {
                Words("Read along stopped", "This book's audio or the speech model couldn't be read. The text so far is kept.", colors)
                Choice("Try again", colors, main = true, readAlongs::tryAgain)
            }
        }
    }

/** Says what the listener is waiting for when the voice is where no text is yet. */
fun whyNoText(rest: Rest?): String = when (rest) {
    Rest.LowBattery -> "Paused to save battery. Charge your phone to go on."
    Rest.TooHot -> "Paused until your phone cools down."
    Rest.ScreenOff, null -> "Listening for the words…"
}

@Composable
private fun NeedsBook(download: Download?, colors: BookColors, onDownload: () -> Unit) {
    val coming = when (download) {
        is Download.Waiting -> download.fraction
        is Download.Running -> download.fraction
        is Download.Preparing, is Download.Done -> 1f
        is Download.Paused, null -> null
    }
    if (coming != null) {
        Words("Downloading this book", "Read along starts when it's on this phone.", colors)
        Progress(coming, colors)
    } else {
        Words("Read along", "It works for books downloaded to this phone. This one is streamed.", colors)
        Choice(if (download == null) "Download the book" else "Go on with the download", colors, main = true, onDownload)
    }
}

@Composable
private fun NeedsSpeech(needs: ReadAlongState.NeedsSpeech, readAlongs: ReadAlongs, colors: BookColors, onLanguage: () -> Unit) {
    val model = needs.language.model
    when (val state = needs.state) {
        is ModelState.Downloading -> {
            Words("Adding ${needs.language} speech", "${(state.fraction * 100).toInt()}% of ${model.megabytes} MB", colors)
            Progress(state.fraction, colors)
        }
        is ModelState.Missing -> {
            Words("Read along", problemInWords(state.problem) ?: ABOUT, colors)
            val left = ((1 - state.fraction) * model.megabytes).toInt()
            val add = if (state.fraction > 0) "Go on, $left MB left" else "Add ${needs.language} speech, ${model.megabytes} MB"
            Choice(add, colors, main = true) { readAlongs.models.download(model) }
            Choice("This book isn't in ${needs.language}", colors, main = false, onLanguage)
        }
        ModelState.Ready -> Unit
    }
}

private const val ABOUT =
    "Follow the words as they are spoken. Your phone writes them down itself, with a speech model you download once. Nothing leaves your phone."

private fun problemInWords(problem: ModelProblem?): String? = when (problem) {
    ModelProblem.Offline -> "The download stopped. Check your connection and go on."
    ModelProblem.NoSpace -> "Your phone doesn't have enough free space for the speech model."
    ModelProblem.Damaged -> "The download was damaged. Try again."
    null -> null
}

@Composable
private fun Words(title: String, note: String, colors: BookColors) = Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
    Text(title, Type.section, color = colors.onField)
    if (note.isNotEmpty()) Text(note, Type.body, color = colors.onField.copy(alpha = 0.84f))
}

@Composable
private fun Choice(label: String, colors: BookColors, main: Boolean, onClick: () -> Unit) = Box(
    Modifier.pressable(onClick = onClick)
        .background(if (main) colors.light else Color.White.copy(alpha = 0.1f), CircleShape)
        .heightIn(min = 48.dp)
        .padding(horizontal = 22.dp, vertical = 10.dp),
    Alignment.Center,
) { Text(label, Type.button, color = if (main) colors.deep else colors.onField) }

@Composable
private fun Progress(fraction: Float, colors: BookColors) = Box(
    Modifier.fillMaxWidth().height(5.dp).drawBehind {
        val round = CornerRadius(size.height / 2)
        drawRoundRect(colors.onField.copy(alpha = 0.24f), cornerRadius = round)
        drawRoundRect(colors.light, size = Size(size.width * fraction.coerceIn(0f, 1f), size.height), cornerRadius = round)
    },
)
