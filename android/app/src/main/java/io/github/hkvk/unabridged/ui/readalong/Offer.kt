package io.github.hkvk.unabridged.ui.readalong

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import io.github.hkvk.unabridged.audible.Download
import io.github.hkvk.unabridged.readalong.ReadAlongState
import io.github.hkvk.unabridged.readalong.ReadingLook
import io.github.hkvk.unabridged.readalong.engine.ModelProblem
import io.github.hkvk.unabridged.readalong.engine.ModelState
import io.github.hkvk.unabridged.readalong.engine.SpeechModel
import io.github.hkvk.unabridged.readalong.engine.SpokenLanguage
import io.github.hkvk.unabridged.readalong.engine.choose
import io.github.hkvk.unabridged.readalong.engine.mayLackMemory
import io.github.hkvk.unabridged.theme.BookColors
import io.github.hkvk.unabridged.theme.DarkPage
import io.github.hkvk.unabridged.theme.LightPage
import io.github.hkvk.unabridged.theme.LocalPageColors
import io.github.hkvk.unabridged.theme.Type
import io.github.hkvk.unabridged.ui.kit.QuietButton
import io.github.hkvk.unabridged.ui.kit.SolidButton
import io.github.hkvk.unabridged.ui.kit.Text
import io.github.hkvk.unabridged.ui.kit.forButtons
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

/**
 * What stands in the text's place while there is none, and how to get it. It only moves while it is [seen]. With large
 * text or on a small phone it can be longer than the panel, and then scrolls where the listener [canScroll]. Otherwise
 * it leaves every drag to the player.
 */
@Composable
fun Offer(state: ReadAlongState, does: OfferActions, seen: Boolean, canScroll: Boolean, colors: BookColors, modifier: Modifier = Modifier) {
    val scroll = rememberScrollState()
    val isLonger by remember(scroll) { derivedStateOf { scroll.maxValue > 0 } }
    Column(Modifier.verticalScroll(scroll, enabled = canScroll && isLonger).then(modifier).fillMaxWidth(), Arrangement.spacedBy(16.dp)) {
        when (state) {
            is ReadAlongState.NeedsBook -> NeedsBook(state.download, colors, does.downloadBook)
            is ReadAlongState.NeedsSpeech -> NeedsSpeech(state, does, colors)
            is ReadAlongState.NotInLanguage -> {
                Line("Read along isn’t available for books in ${state.language} yet", colors)
                QuietButton("This book isn’t in ${state.language}", colors = colors.forButtons(), onClick = does.chooseLanguage)
            }
            is ReadAlongState.Reading -> {
                Line(state.note ?: "Transcribing this chapter", colors)
                if (state.stuck) SolidButton("Try again", colors = colors.forButtons(), onClick = does.tryAgain)
                if (state.note == null && seen) LinesToCome(colors)
            }
        }
    }
}

@Composable
private fun LinesToCome(colors: BookColors) = CompositionLocalProvider(LocalPageColors provides if (colors.dark) DarkPage else LightPage) {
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
        SolidButton(if (download == null) "Download the book" else "Go on with the download", colors = colors.forButtons(), onClick = onDownload)
    }
}

@Composable
private fun NeedsSpeech(needs: ReadAlongState.NeedsSpeech, does: OfferActions, colors: BookColors) {
    val coming = needs.options.firstNotNullOfOrNull { it.state as? ModelState.Downloading }
    if (coming != null) {
        Line("Adding ${needs.language} speech", colors)
        Progress(coming.fraction, colors)
        return
    }
    var picked by remember(needs.language) { mutableStateOf<SpeechModel?>(null) }
    // Until the listener picks one, what they started before, or else the recommended one.
    val choice = needs.options.find { it.model == picked } ?: choose(needs.options)
    val (model, state) = choice
    if (state !is ModelState.Missing) return
    Line(problemInWords(state.problem) ?: "Your phone writes the words down as you listen. Nothing leaves it.", colors)
    val context = LocalContext.current
    if (remember { mayLackMemory(context) }) {
        Text("Your phone has little memory, so the words may pause or fall behind.", Type.body, color = colors.onField)
    }
    if (needs.options.size > 1) {
        Column(Modifier.selectableGroup(), Arrangement.spacedBy(8.dp)) {
            needs.options.forEachIndexed { index, option ->
                SpeechOption(option.model, needs.language, recommended = index == 0, chosen = option == choice, colors) { picked = option.model }
            }
        }
    }
    val left = ((1 - state.fraction) * model.megabytes).toInt()
    val add = if (state.fraction > 0) "Go on, $left MB left" else "Add ${needs.language} speech, ${model.megabytes} MB"
    SolidButton(add, colors = colors.forButtons()) { does.addSpeech(model) }
    if (needs.options.size == 1) alsoReads(model, needs.language)?.let { Text(it, Type.body, color = colors.onField) }
    QuietButton("This book isn’t in ${needs.language}", colors = colors.forButtons(), onClick = does.chooseLanguage)
}

/** One of a few speech models to pick from. The chosen one is filled in. */
@Composable
private fun SpeechOption(model: SpeechModel, language: SpokenLanguage, recommended: Boolean, chosen: Boolean, colors: BookColors, onPick: () -> Unit) = Column(
    Modifier.fillMaxWidth().pressable(role = Role.RadioButton, pressedScale = 0.98f, onClick = onPick).semantics { selected = chosen }
        .background(if (chosen) colors.light else colors.fill, RoundedCornerShape(20.dp)).padding(horizontal = 16.dp, vertical = 11.dp),
) {
    val ink = if (chosen) colors.onLight else colors.onField
    Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
        Text("${titleOf(model)}, ${model.megabytes} MB", Type.button, Modifier.weight(1f), ink)
        if (recommended) Text("Recommended", Type.tab, Modifier.border(1.dp, ink.copy(alpha = 0.5f), CircleShape).padding(horizontal = 9.dp, vertical = 3.dp), ink)
    }
    Text(noteOn(model, language), Type.small, color = ink.copy(alpha = 0.8f))
}

private fun titleOf(model: SpeechModel) = when {
    model.isPack -> "Language pack"
    model == SpeechModel.English -> "Parakeet"
    else -> "Whisper"
}

/** What sets [model] apart from the others that read [language]. */
internal fun noteOn(model: SpeechModel, language: SpokenLanguage): String = when {
    model.isPack -> listOfNotNull("Smallest, and needs the least memory. Lights each word.", alsoReads(model, language)).joinToString(" ")
    model == SpeechModel.English -> "Made for English. Lights each word."
    else -> "Lights whole lines, not words. Also reads ${SpokenLanguage.readByWhisper - 1} more languages."
}

/** "Also reads Tamil, Telugu and Kannada.", or null when [model] is for [language] alone. */
internal fun alsoReads(model: SpeechModel, language: SpokenLanguage): String? {
    val others = (model.languages - language).map { it.name }
    return when (others.size) {
        0 -> null
        1 -> "Also reads ${others.single()}."
        else -> "Also reads ${others.dropLast(1).joinToString()} and ${others.last()}."
    }
}

internal fun problemInWords(problem: ModelProblem?): String? = when (problem) {
    ModelProblem.Offline -> "You’re offline"
    ModelProblem.NoSpace -> "Your phone is too full for the speech model"
    ModelProblem.Damaged -> "The download was damaged"
    null -> null
}

@Composable
private fun Line(text: String, colors: BookColors) = Text(text, Type.section, color = colors.onField)

@Composable
private fun Progress(fraction: Float, colors: BookColors) = Box(
    Modifier.fillMaxWidth().height(5.dp).drawBehind {
        val round = CornerRadius(size.height / 2)
        drawRoundRect(colors.onField.copy(alpha = 0.24f), cornerRadius = round)
        drawRoundRect(colors.light, size = Size(size.width * fraction.coerceIn(0f, 1f), size.height), cornerRadius = round)
    },
)
