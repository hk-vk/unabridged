package io.github.hkvk.unabridged.states

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import io.github.hkvk.unabridged.app
import io.github.hkvk.unabridged.book.Chapter
import io.github.hkvk.unabridged.readalong.LinePlace
import io.github.hkvk.unabridged.readalong.LineStyle
import io.github.hkvk.unabridged.readalong.LinesAhead
import io.github.hkvk.unabridged.readalong.ReadAlongState
import io.github.hkvk.unabridged.readalong.ReadingLook
import io.github.hkvk.unabridged.readalong.engine.Choice
import io.github.hkvk.unabridged.readalong.engine.ModelProblem
import io.github.hkvk.unabridged.readalong.engine.ModelState
import io.github.hkvk.unabridged.readalong.engine.SpokenLanguage
import io.github.hkvk.unabridged.readalong.engine.TimedLine
import io.github.hkvk.unabridged.readalong.engine.TimedText
import io.github.hkvk.unabridged.readalong.engine.TimedWord
import io.github.hkvk.unabridged.readalong.engine.offered
import io.github.hkvk.unabridged.theme.BookColors
import io.github.hkvk.unabridged.ui.readalong.Lines
import io.github.hkvk.unabridged.ui.readalong.Offer
import io.github.hkvk.unabridged.ui.readalong.OfferActions
import io.github.hkvk.unabridged.ui.readalong.ReadingBook
import io.github.hkvk.unabridged.ui.readalong.ReadingSheet
import io.github.hkvk.unabridged.ui.readalong.TextSearch
import io.github.hkvk.unabridged.ui.sheet.Sheet
import io.github.hkvk.unabridged.ui.sheet.forSheet

private val colors = BookColors.from(Color(0xFF7A3B2E))
private val nothing = ReadAlongState.Reading(TimedText.Empty, null)

/** With the recommended speech in [state], and none of the rest. */
private fun needs(language: SpokenLanguage, state: ModelState = ModelState.Missing()) =
    ReadAlongState.NeedsSpeech(language, offered(language.models.mapIndexed { index, model -> Choice(model, if (index == 0) state else ModelState.Missing()) }))

/** Read along with made-up text and a voice that only the clock hears. The buttons change nothing. */
val readAlongStates: Map<String, @Composable () -> Unit> = mapOf(
    "read" to { Voiced(ReadingLook()) },
    "read-large" to { Voiced(ReadingLook(size = 4)) },
    "read-lines-only" to { Voiced(ReadingLook(), linesOnly) },
    "read-sentences" to { Voiced(ReadingLook(style = LineStyle.Sentences)) },
    "read-top" to { Voiced(ReadingLook(place = LinePlace.Top)) },
    "read-bottom" to { Voiced(ReadingLook(place = LinePlace.Bottom)) },
    "read-faded" to { Voiced(ReadingLook(ahead = LinesAhead.Faded)) },
    "read-blurred" to { Voiced(ReadingLook(ahead = LinesAhead.Blurred)) },
    "read-dots" to { Voiced(ReadingLook(ahead = LinesAhead.Dots)) },
    "read-blocks" to { Voiced(ReadingLook(ahead = LinesAhead.Blocks)) },
    "read-hidden" to { Voiced(ReadingLook(ahead = LinesAhead.Hidden)) },
    "read-search" to { Searched("the") },
    "read-search-none" to { Searched("submarine") },
    "read-options" to { Options() },
    "read-writing" to { Offered(nothing) },
    "read-press-play" to { Offered(nothing.copy(note = "Press play to see the words")) },
    "read-offline" to { Offered(nothing.copy(note = "You're offline", stuck = true)) },
    "read-needs-speech" to { Offered(needs(SpokenLanguage.English)) },
    "read-needs-speech-small-phone" to { Offered(needs(SpokenLanguage.English).let { it.copy(options = it.options.reversed()) }) },
    "read-needs-pack-or-whisper" to { Offered(needs(SpokenLanguage.Swedish)) },
    "read-needs-pack" to { Offered(needs(SpokenLanguage.Malayalam)) },
    "read-adding-speech" to { Offered(needs(SpokenLanguage.English, ModelState.Downloading(0.4f))) },
    "read-speech-stopped" to { Offered(needs(SpokenLanguage.English, ModelState.Missing(0.4f, ModelProblem.Offline))) },
    "read-needs-book" to { Offered(ReadAlongState.NeedsBook(null)) },
    "read-language" to { Offered(ReadAlongState.NotInLanguage("Welsh")) },
)

private val sentences = listOf(
    listOf("The harbour was quiet", "when the last boat came in,", "its lamp swinging low over the water."),
    listOf("Nobody waved."),
    listOf("Mira counted the crates", "as the men set them down,", "and wrote each number in the book."),
    listOf("Nine, then ten, then nothing."),
    listOf("One was missing."),
    listOf("She looked along the pier", "to where the fog began,", "and for a moment she thought she heard someone laugh."),
    listOf("The men had stopped talking."),
)

private const val LETTER_MS = 62L

/** The sentences over and over, read at an even pace. */
private val text = textOf(timesWords = true)

/** The same from a model that only times lines. */
private val linesOnly = textOf(timesWords = false)

private fun textOf(timesWords: Boolean): TimedText {
    var ms = 1_000L
    val lines = List(8) { sentences }.flatten().flatMap { phrases ->
        phrases.mapIndexed { index, phrase ->
            val words = phrase.split(' ').map { word ->
                val start = ms
                ms += (word.length + 1) * LETTER_MS
                TimedWord(word, start, ms - 40)
            }
            ms += 260
            TimedLine(words, opens = index == 0, timesWords)
        }
    }
    return TimedText.of(lines, untilMs = ms)
}

@Composable
private fun Card(content: @Composable () -> Unit) = Box(Modifier.fillMaxSize().background(colors.field).padding(top = 124.dp)) {
    Box(Modifier.fillMaxSize().background(colors.panel, RoundedCornerShape(topStart = 28.dp, topEnd = 28.dp)).padding(bottom = 160.dp)) { content() }
}

@Composable
private fun Voiced(look: ReadingLook, text: TimedText = io.github.hkvk.unabridged.states.text) = Card {
    var ms by remember { mutableLongStateOf(12_000L) }
    LaunchedEffect(Unit) {
        var last = withFrameNanos { it }
        while (true) withFrameNanos {
            ms += (it - last) / 1_000_000
            last = it
        }
    }
    BoxWithConstraints { Lines(text, { ms }, look, colors, 24.dp, maxHeight, canScroll = true, { ms = it }, {}) }
}

@Composable
private fun Offered(state: ReadAlongState) = Card {
    Offer(state, OfferActions({}, {}, {}, {}), seen = true, canScroll = true, colors, Modifier.padding(start = 24.dp, end = 24.dp, top = 34.dp, bottom = 24.dp))
}

@Composable
private fun Searched(words: String) = Card {
    val chapters = List(4) { Chapter(listOf("The harbour", "Nine crates", "Fog", "The other boat")[it], it * 60_000L, 60_000L) }
    TextSearch(text, chapters, colors, 24.dp, {}, remember { TextFieldState(words) }) {}
}

/** These are the listener's own choices, and stay. */
@Composable
private fun Options() {
    Voiced(ReadingLook())
    ReadingSheet(rememberSheet(Sheet.Reading), LocalContext.current.app.readAlong.choices, ReadingBook("made-up") {}, colors.forSheet())
}
