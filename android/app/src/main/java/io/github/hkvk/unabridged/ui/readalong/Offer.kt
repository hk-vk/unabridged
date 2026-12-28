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
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.unit.dp
import io.github.hkvk.unabridged.audible.Download
import io.github.hkvk.unabridged.readalong.ReadAlongState
import io.github.hkvk.unabridged.readalong.ReadingLook
import io.github.hkvk.unabridged.readalong.engine.ModelProblem
import io.github.hkvk.unabridged.readalong.engine.ModelState
import io.github.hkvk.unabridged.readalong.engine.SpeechModel
import io.github.hkvk.unabridged.theme.BookColors
import io.github.hkvk.unabridged.theme.DarkPage
import io.github.hkvk.unabridged.theme.LocalPageColors
import io.github.hkvk.unabridged.theme.Type
import io.github.hkvk.unabridged.ui.kit.Text
import io.github.hkvk.unabridged.ui.kit.pressable
import io.github.hkvk.unabridged.ui.loading.Skeleton
import io.github.hkvk.unabridged.ui.loading.TextBlock

/** What the listener can do about text that isn't there. */
class OfferActions(
    val downloadBook: () -> Unit,
    val addSpeech: (SpeechModel) -> Unit,
    val chooseLanguage: () -> Unit,
    val tryAgain: () -> Unit,
)

/** What stands in the text's place while there is none, and how to get it. It only moves while it is [seen]. */
@Composable
fun Offer(state: ReadAlongState, does: OfferActions, seen: Boolean, colors: BookColors, modifier: Modifier = Modifier) =
    Column(modifier.fillMaxWidth(), Arrangement.spacedBy(16.dp)) {
        when (state) {
            is ReadAlongState.NeedsBook -> NeedsBook(state.download, colors, does.downloadBook)
            is ReadAlongState.NeedsSpeech -> NeedsSpeech(state, does, colors)
            is ReadAlongState.NotInLanguage -> {
                Line("Read along isn't available for books in ${state.language} yet", colors)
                Choice("This book isn't in ${state.language}", colors, main = false, does.chooseLanguage)
            }
            is ReadAlongState.Reading -> {
                Line(state.note ?: "Transcribing this chapter", colors)
                if (state.stuck) Choice("Try again", colors, main = true, does.tryAgain)
                if (state.note == null && seen) LinesToCome(colors)
            }
        }
    }

@Composable
private fun LinesToCome(colors: BookColors) = CompositionLocalProvider(LocalPageColors provides DarkPage) {
    Skeleton(Modifier.clearAndSetSemantics {}) {
        Column(Modifier.padding(top = 10.dp), Arrangement.spacedBy(10.dp)) {
            for (share in listOf(1f, 0.86f, 0.95f, 0.7f, 0.9f)) TextBlock(ReadingLook().textStyle(), share, color = colors.onField.copy(alpha = 0.16f))
        }
    }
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
        Line("Downloading this book", colors)
        Progress(coming, colors)
    } else {
        Line("Audible only sends this book as a download", colors)
        Choice(if (download == null) "Download the book" else "Go on with the download", colors, main = true, onDownload)
    }
}

@Composable
private fun NeedsSpeech(needs: ReadAlongState.NeedsSpeech, does: OfferActions, colors: BookColors) {
    val model = needs.language.model
    when (val state = needs.state) {
        is ModelState.Downloading -> {
            Line("Adding ${needs.language} speech", colors)
            Progress(state.fraction, colors)
        }
        is ModelState.Missing -> {
            Line(problemInWords(state.problem) ?: "Your phone writes the words down as you listen. Nothing leaves it.", colors)
            val left = ((1 - state.fraction) * model.megabytes).toInt()
            val add = if (state.fraction > 0) "Go on, $left MB left" else "Add ${needs.language} speech, ${model.megabytes} MB"
            Choice(add, colors, main = true) { does.addSpeech(model) }
            Choice("This book isn't in ${needs.language}", colors, main = false, does.chooseLanguage)
        }
        ModelState.Ready -> Unit
    }
}

private fun problemInWords(problem: ModelProblem?): String? = when (problem) {
    ModelProblem.Offline -> "You're offline"
    ModelProblem.NoSpace -> "Your phone is too full for the speech model"
    ModelProblem.Damaged -> "The download was damaged"
    null -> null
}

@Composable
private fun Line(text: String, colors: BookColors) = Text(text, Type.section, color = colors.onField)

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
