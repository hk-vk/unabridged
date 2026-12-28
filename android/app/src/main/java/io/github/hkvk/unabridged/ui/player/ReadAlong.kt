package io.github.hkvk.unabridged.ui.player

import android.os.SystemClock
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.collectIsDraggedAsState
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.role
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.github.hkvk.unabridged.app
import io.github.hkvk.unabridged.playback.Playback
import io.github.hkvk.unabridged.readalong.ReadAlongState
import io.github.hkvk.unabridged.readalong.engine.TimedLine
import io.github.hkvk.unabridged.readalong.engine.TimedText
import io.github.hkvk.unabridged.theme.BookColors
import io.github.hkvk.unabridged.theme.Type
import io.github.hkvk.unabridged.ui.kit.Text
import io.github.hkvk.unabridged.ui.readalong.Offer
import io.github.hkvk.unabridged.ui.readalong.textStyle
import io.github.hkvk.unabridged.ui.readalong.whyNoText
import kotlinx.coroutines.awaitCancellation
import kotlinx.coroutines.delay

/** Where the spoken line rests below the panel's top, closed and open. */
private const val CLOSED_LINE_TOP = 24
private const val OPEN_LINE_TOP = 170

/** How long the text stays where the listener scrolled it. */
private const val RESUME_AFTER_MS = 2_200L

/** The book's words, following the voice. Closed, it is a sheet peeking up from the bottom that shows the spoken line. */
@Composable
fun ReadAlong(
    state: ReadAlongState,
    playback: Playback,
    head: PlayHead,
    motion: PlayerMotion,
    layout: PlayerLayout,
    colors: BookColors,
    onLanguage: () -> Unit,
) {
    val open = motion.stage == READING
    val reading = state as? ReadAlongState.Reading
    val hasWords by remember(reading?.text) { derivedStateOf { reading?.text?.covers(head.positionMs) == true } }
    Box(
        Modifier
            .offset(y = layout.panelTop.dp)
            .fillMaxWidth()
            .height(layout.panelHeight.dp)
            .graphicsLayer {
                translationY = -motion.reading * layout.readTravel * density
                compositingStrategy = CompositingStrategy.Offscreen
            }
            .drawWithContent {
                drawContent()
                val edge = Color.Black.copy(alpha = 1 - motion.reading)
                drawRect(
                    Brush.verticalGradient(0f to edge, 0.14f to Color.Black, 0.82f to Color.Black, 1f to edge),
                    blendMode = BlendMode.DstIn,
                )
            },
    ) {
        Box(
            Modifier.fillMaxSize().graphicsLayer { alpha = (1 - motion.reading * 1.4f).coerceAtLeast(0f) }
                .background(colors.panel, RoundedCornerShape(topStart = 30.dp, topEnd = 30.dp)),
        )
        Box(
            Modifier.align(Alignment.TopCenter).padding(top = 9.dp).size(34.dp, 4.dp)
                .graphicsLayer { alpha = (1 - motion.reading * 3).coerceAtLeast(0f) }
                .background(Color.White.copy(alpha = 0.45f), CircleShape),
        )
        // Behind, there is still what was written before to read.
        if (reading != null && reading.text.lines.isNotEmpty() && (hasWords || open)) {
            Lines(reading.text, playback, head, motion, layout, colors)
            if (!hasWords) Waiting(whyNoText(reading.rest), colors, Modifier.align(Alignment.BottomCenter))
        } else {
            Offer(
                state, LocalContext.current.app.readAlong, colors, onLanguage,
                Modifier.restingIn(motion).padding(start = layout.left.dp, end = layout.left.dp, top = OPEN_LINE_TOP.dp),
            )
        }
        if (!open) {
            Box(
                Modifier.fillMaxSize().clickable(null, null) { motion.go(READING) }.clearAndSetSemantics {
                    contentDescription = "Open read along"
                    role = Role.Button
                    onClick { motion.go(READING); true }
                },
            )
        }
    }
}

/** Moves what rests at the reading line up to the panel's top, and makes it smaller, as the panel closes. */
private fun Modifier.restingIn(motion: PlayerMotion) = fillMaxSize().graphicsLayer {
    val shown = 0.78f + 0.22f * motion.reading
    transformOrigin = TransformOrigin(0f, OPEN_LINE_TOP.dp.toPx() / size.height)
    scaleX = shown
    scaleY = shown
    translationY = (1 - motion.reading) * (CLOSED_LINE_TOP - OPEN_LINE_TOP) * density
}

@Composable
private fun Lines(text: TimedText, playback: Playback, head: PlayHead, motion: PlayerMotion, layout: PlayerLayout, colors: BookColors) {
    val list = rememberLazyListState()
    val current by remember(text) { derivedStateOf { text.lineAt(head.positionMs) } }
    val held by list.interactionSource.collectIsDraggedAsState()
    val look by LocalContext.current.app.readAlong.choices.look.collectAsStateWithLifecycle()
    val style = remember(look) { look.textStyle() }
    val keys = remember(text) { keysOf(text) }

    var resumeAt by remember { mutableLongStateOf(0) }
    LaunchedEffect(current, held, look) {
        if (held) {
            resumeAt = SystemClock.uptimeMillis() + RESUME_AFTER_MS
            awaitCancellation()
        }
        delay(resumeAt - SystemClock.uptimeMillis())
        list.animateScrollToItem(current)
    }
    LazyColumn(
        Modifier.restingIn(motion),
        list,
        PaddingValues(layout.left.dp, OPEN_LINE_TOP.dp, layout.left.dp, layout.panelHeight.dp),
        userScrollEnabled = motion.stage == READING,
    ) {
        itemsIndexed(text.lines, { index, _ -> keys[index] }) { index, line ->
            Line(line, index - current, head, motion, colors, style) { if (motion.stage == READING) playback.jumpTo(line.startMs) }
        }
    }
}

/** Each line by its time, so the list stays put when text arrives above it. Two lines at one moment still differ. */
private fun keysOf(text: TimedText): LongArray {
    var last = -1L
    return LongArray(text.lines.size) { index -> maxOf(text.lines[index].startMs, last + 1).also { last = it } }
}

@Composable
private fun Waiting(note: String, colors: BookColors, modifier: Modifier) = Text(
    note,
    Type.small,
    modifier.padding(bottom = 64.dp).background(colors.panel, CircleShape).padding(horizontal = 16.dp, vertical = 8.dp),
    colors.onField,
)

@Composable
private fun Line(line: TimedLine, fromCurrent: Int, head: PlayHead, motion: PlayerMotion, colors: BookColors, style: TextStyle, onClick: () -> Unit) {
    val word by remember(line, fromCurrent) {
        derivedStateOf { if (fromCurrent == 0) line.wordAt(head.positionMs) else -1 }
    }
    val words = buildAnnotatedString {
        line.words.forEachIndexed { index, spoken ->
            val color = when {
                fromCurrent != 0 || index < word -> colors.onField
                index == word -> colors.glow
                else -> colors.onField.copy(alpha = 0.62f)
            }
            withStyle(SpanStyle(color)) { append(spoken.text) }
            if (index < line.words.lastIndex) append(' ')
        }
    }
    BasicText(
        words,
        Modifier.fillMaxWidth().clickable(null, null, onClick = onClick).padding(vertical = 7.dp).graphicsLayer {
            alpha = when {
                fromCurrent == 0 -> 1f
                fromCurrent < 0 -> motion.reading * 0.42f
                else -> motion.reading * 0.62f
            }
        },
        style,
    )
}
