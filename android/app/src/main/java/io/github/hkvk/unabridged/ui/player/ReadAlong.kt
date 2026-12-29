package io.github.hkvk.unabridged.ui.player

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.RectangleShape
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.github.hkvk.unabridged.R
import io.github.hkvk.unabridged.app
import io.github.hkvk.unabridged.book.Chapter
import io.github.hkvk.unabridged.playback.Playback
import io.github.hkvk.unabridged.playback.Sleep
import io.github.hkvk.unabridged.readalong.ReadAlongState
import io.github.hkvk.unabridged.readalong.engine.TimedText
import io.github.hkvk.unabridged.theme.BookColors
import io.github.hkvk.unabridged.theme.Type
import io.github.hkvk.unabridged.ui.kit.IconButton
import io.github.hkvk.unabridged.ui.kit.Text
import io.github.hkvk.unabridged.ui.kit.pressable
import io.github.hkvk.unabridged.ui.readalong.Lines
import io.github.hkvk.unabridged.ui.readalong.Offer
import io.github.hkvk.unabridged.ui.readalong.OfferActions
import io.github.hkvk.unabridged.ui.readalong.TextSearch

/** How much before a line starts it lights up, as the desktop app does it. */
private const val LEAD_MS = 150

/** Keeps the screen awake while reading live text, unless searching, paused, or a sleep timer is running. */
internal fun shouldKeepScreenAwake(
    stage: Int,
    searching: Boolean,
    hasText: Boolean,
    playing: Boolean,
    sleep: Sleep,
): Boolean = stage == READING && !searching && hasText && playing && sleep == Sleep.Off

/** The book's words on a card in its colour, following the voice. It comes up from below as the listener scrolls down. */
@Composable
fun ReadAlong(
    state: ReadAlongState,
    chapters: List<Chapter>,
    playback: Playback,
    head: PlayHead,
    motion: PlayerMotion,
    layout: PlayerLayout,
    colors: BookColors,
    onLook: () -> Unit,
    onLanguage: () -> Unit,
) {
    val app = LocalContext.current.app
    val look by app.readAlong.choices.look.collectAsStateWithLifecycle()
    val speed by app.settings.speed.collectAsStateWithLifecycle()
    val now by playback.now.collectAsStateWithLifecycle()
    val sleep by playback.sleep.state.collectAsStateWithLifecycle()
    val hasText = state is ReadAlongState.Reading && state.text.lines.isNotEmpty()
    val keepAwake = shouldKeepScreenAwake(motion.stage, motion.searching, hasText, now?.playing == true, sleep)
    val view = LocalView.current
    DisposableEffect(view, keepAwake) {
        if (keepAwake) view.keepScreenOn = true
        onDispose { if (keepAwake) view.keepScreenOn = false }
    }
    val seen by remember(motion) { derivedStateOf { motion.reading > 0f } }
    val innerHeight = (layout.panelHeight - layout.panelTopInset - layout.panelBottomInset).coerceAtLeast(1f)
    val panelShape = if (layout.sideBySide) RectangleShape else RoundedCornerShape(topStart = 28.dp, topEnd = 28.dp)
    Box(
        Modifier
            .offset(y = layout.panelTop.dp)
            .width(layout.panelWidth.dp)
            .fillMaxHeight()
            .graphicsLayer { translationY = -motion.reading * layout.readTravel * density }
            .clip(panelShape)
            .background(colors.panel),
    ) {
        Box(
            Modifier.fillMaxWidth()
                .height(layout.panelHeight.dp)
                .padding(top = layout.panelTopInset.dp, bottom = layout.panelBottomInset.dp),
        ) {
            val reading = state as? ReadAlongState.Reading
            if (motion.searching) {
                TextSearch(reading?.text ?: TimedText.Empty, chapters, colors, layout.panelSide.dp, playback::jumpTo) { motion.searching = false }
            } else if (reading != null && reading.text.lines.isNotEmpty()) {
                Lines(
                    reading.text, { head.positionMs + (LEAD_MS * speed).toLong() }, reading.timesWords, look, colors,
                    layout.panelSide.dp, innerHeight.dp, canScroll = motion.stage == READING, playback::jumpTo, onLook,
                )
                val hasWords by remember(reading.text) { derivedStateOf { reading.text.covers(head.positionMs) } }
                if (!hasWords) Waiting(reading.note ?: "Catching up…", colors, Modifier.align(Alignment.BottomStart))
                // In the panel's own colour, so it only keeps the text from running through the buttons.
                Row(Modifier.align(Alignment.BottomEnd).padding(end = 16.dp, bottom = 14.dp).background(colors.panel, CircleShape)) {
                    Box(Modifier.pressable("Text options", onClick = onLook).size(48.dp), Alignment.Center) {
                        Text("Aa", Type.button, Modifier.clearAndSetSemantics {}, colors.onField)
                    }
                    IconButton(R.drawable.ic_search, "Search the text", colors.onField, { motion.searching = true }, iconSize = 21.dp)
                }
            } else {
                val does = with(app.readAlong) { OfferActions(::downloadBook, models::download, onLanguage, ::tryAgain) }
                Offer(state, does, seen, colors, Modifier.padding(start = layout.panelSide.dp, end = layout.panelSide.dp, top = 34.dp))
            }
        }
    }
}

@Composable
private fun Waiting(note: String, colors: BookColors, modifier: Modifier) = Text(
    note,
    Type.small,
    modifier.padding(start = 20.dp, end = 124.dp, bottom = 22.dp).background(colors.field, CircleShape).padding(horizontal = 16.dp, vertical = 8.dp),
    colors.onField,
)
