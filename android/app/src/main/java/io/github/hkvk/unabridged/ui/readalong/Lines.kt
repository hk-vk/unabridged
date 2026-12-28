package io.github.hkvk.unabridged.ui.readalong

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.animateScrollBy
import androidx.compose.foundation.interaction.collectIsDraggedAsState
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawWithCache
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Paint
import androidx.compose.ui.graphics.drawscope.clipRect
import androidx.compose.ui.graphics.withSaveLayer
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import io.github.hkvk.unabridged.R
import io.github.hkvk.unabridged.readalong.LineStyle
import io.github.hkvk.unabridged.readalong.ReadingLook
import io.github.hkvk.unabridged.readalong.engine.TimedText
import io.github.hkvk.unabridged.theme.BookColors
import io.github.hkvk.unabridged.ui.kit.IconButton
import io.github.hkvk.unabridged.ui.kit.Swap
import io.github.hkvk.unabridged.ui.kit.animationsOn

private const val GLIDE_MS = 800

/** The lines of a sentence stay close together, and sentences apart. */
private const val WITHIN_SENTENCE = 3
private const val BETWEEN_SENTENCES = 13

/** The part of the height, below the resting place, that the voice may move down through before the text follows. */
private const val ROOM = 0.3f

/** The button back to the voice sits above the one that searches. */
private const val BACK_ABOVE = 70

/**
 * The book's words in a space [height] tall, following the voice until the listener scrolls. [voiceMs] is where the
 * voice is, and [timesWords] says that each word has its own moment.
 */
@Composable
fun Lines(
    text: TimedText,
    voiceMs: () -> Long,
    timesWords: Boolean,
    look: ReadingLook,
    colors: BookColors,
    side: Dp,
    height: Dp,
    canScroll: Boolean,
    onJump: (Long) -> Unit,
    onLook: () -> Unit,
) {
    val shown = remember(text, look.style) { if (look.style == LineStyle.Sentences) text.bySentence() else text }
    val lines = shown.lines
    val keys = remember(shown) { keysOf(shown) }
    val current by remember(shown) { derivedStateOf { shown.lineAt(voiceMs()) } }
    val glides by produceState(true) { value = animationsOn() }
    val style = remember(look) { look.textStyle() }
    val list = rememberLazyListState()
    val following = remember(look) { Following() }
    val held by list.interactionSource.collectIsDraggedAsState()
    LaunchedEffect(held) { if (held) following.browsing = true }
    LaunchedEffect(current, following, following.browsing) {
        if (following.browsing) return@LaunchedEffect
        val opens = lines.getOrNull(current)?.opens ?: return@LaunchedEffect
        if (following.placed) list.bring(current, centre = opens || following.returning, glides) else list.scrollToItem(current)
        following.placed = true
        following.returning = false
    }
    Box(Modifier.fillMaxSize()) {
        LazyColumn(
            Modifier.fillMaxSize().fadingEdges(),
            list,
            PaddingValues(side, height * look.place.share, side, height),
            userScrollEnabled = canScroll,
        ) {
            itemsIndexed(lines, { index, _ -> keys[index] }) { index, line ->
                val moment = if (index < current) When.Heard else if (index == current) When.Now else When.Ahead
                val light = remember(line) { WordLight(line) }
                val lights = moment == When.Now && timesWords && look.style == LineStyle.WordByWord
                val above = if (line.opens) BETWEEN_SENTENCES else WITHIN_SENTENCE
                val below = if (lines.getOrNull(index + 1)?.opens != false) BETWEEN_SENTENCES else WITHIN_SENTENCE
                SpokenLine(
                    line, moment, following.browsing, look.ahead,
                    if (lights) ({ if (glides) light.edgeAt(voiceMs()) else light.wordEndAt(voiceMs()) }) else null,
                    style, colors,
                    onClick = {
                        following.goBack()
                        onJump(line.startMs)
                    },
                    onLook,
                    // Away from the voice, two taps anywhere in the text go back to it.
                    onDoubleClick = if (following.browsing) following::goBack else null,
                    Modifier.padding(top = above.dp, bottom = below.dp),
                )
            }
        }
        val isAbove by remember(shown) { derivedStateOf { current < list.firstVisibleItemIndex } }
        AnimatedVisibility(following.browsing, Modifier.align(Alignment.BottomEnd).padding(end = 16.dp, bottom = BACK_ABOVE.dp), fadeIn(tween(160)), fadeOut(tween(160))) {
            IconButton(
                R.drawable.ic_chevron_down, "Back to the voice", colors.deep, following::goBack,
                Modifier.background(colors.light, CircleShape).rotate(if (isAbove) 180f else 0f), iconSize = 22.dp,
            )
        }
    }
}

/** Whether the text goes with the voice or stays where the listener scrolled it. */
@Stable
private class Following {
    var browsing by mutableStateOf(false)
    var placed = false
    var returning = false

    fun goBack() {
        returning = true
        browsing = false
    }
}

/** Moves a line to the resting place when it should be the [centre], or has come too far from it. */
private suspend fun LazyListState.bring(index: Int, centre: Boolean, glides: Boolean) {
    val line = layoutInfo.visibleItemsInfo.find { it.index == index }
    val room = layoutInfo.viewportSize.height * ROOM
    when {
        line == null || !glides -> scrollToItem(index)
        centre || line.offset < 0 || line.offset + line.size > room -> animateScrollBy(line.offset.toFloat(), tween(GLIDE_MS, easing = Swap))
    }
}

/** Fades only the top and bottom edges in offscreen strips, leaving the middle drawn directly. */
private fun Modifier.fadingEdges() = drawWithCache {
    val topH = size.height * 0.1f
    val bottomY = size.height * 0.84f
    val bottomH = size.height - bottomY
    val paint = Paint()
    val topRect = Rect(0f, 0f, size.width, topH)
    val bottomRect = Rect(0f, bottomY, size.width, size.height)
    val topFade = Brush.verticalGradient(0f to Color.Transparent, 1f to Color.Black, startY = 0f, endY = topH)
    val bottomFade = Brush.verticalGradient(0f to Color.Black, 1f to Color.Transparent, startY = bottomY, endY = size.height)
    onDrawWithContent {
        if (topH > 0f) {
            drawContext.canvas.withSaveLayer(topRect, paint) {
                clipRect(bottom = topH) { this@onDrawWithContent.drawContent() }
                drawRect(topFade, Offset.Zero, Size(size.width, topH), blendMode = BlendMode.DstIn)
            }
        }
        clipRect(top = topH, bottom = bottomY) { this@onDrawWithContent.drawContent() }
        if (bottomH > 0f) {
            drawContext.canvas.withSaveLayer(bottomRect, paint) {
                clipRect(top = bottomY) { this@onDrawWithContent.drawContent() }
                drawRect(bottomFade, Offset(0f, bottomY), Size(size.width, bottomH), blendMode = BlendMode.DstIn)
            }
        }
    }
}

/** Each line by its time, so the list stays put when text arrives above it. Two lines at one moment still differ. */
private fun keysOf(text: TimedText): LongArray {
    var last = -1L
    return LongArray(text.lines.size) { index -> maxOf(text.lines[index].startMs, last + 1).also { last = it } }
}
