package io.github.hkvk.unabridged.ui.player

import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.SizeTransform
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.requiredHeight
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.semantics.ProgressBarRangeInfo
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.progressBarRangeInfo
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.setProgress
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import io.github.hkvk.unabridged.book.clockTime
import io.github.hkvk.unabridged.book.fractionAt
import io.github.hkvk.unabridged.playback.NowPlaying
import io.github.hkvk.unabridged.theme.BookColors
import io.github.hkvk.unabridged.theme.Type
import io.github.hkvk.unabridged.ui.kit.Text
import io.github.hkvk.unabridged.ui.kit.calmScreen
import io.github.hkvk.unabridged.ui.kit.frameClock
import io.github.hkvk.unabridged.ui.kit.pressable
import kotlin.math.abs
import kotlin.math.sin

/** What the middle of the row under the wave says. */
private enum class Middle { Chapter, Moved, Undo }

/**
 * The place in the chapter. Dragging moves from where the listener is, a tap
 * jumps, and either can be undone from the middle of the row below.
 */
@Composable
fun Scrubber(
    now: NowPlaying,
    head: PlayHead,
    speed: Float,
    undoFrom: Long?,
    colors: BookColors,
    onJump: (Long) -> Unit,
    onUndo: () -> Unit,
    /** The player is kept ready while it is closed, where nothing should move. */
    shown: Boolean,
    /** The animated sine wave pauses while the listener is focused on Read Along text. */
    animateWave: Boolean = shown,
    modifier: Modifier = Modifier,
) {
    val onColor = colors.onField
    var dragged by remember { mutableStateOf<Float?>(null) }
    val current by rememberUpdatedState(now)
    // Quantize to whole seconds so Read Along's 20fps PlayHead doesn't re-format strings or redraw a flat scrubber every frame.
    val headSecondMs by remember { derivedStateOf { (head.positionMs / 1_000L) * 1_000L } }
    val fraction = { dragged ?: current.chapter.fractionAt(head.positionMs) }
    val displayFraction = { dragged ?: current.chapter.fractionAt(if (animateWave) head.positionMs else headSecondMs) }
    val jump by rememberUpdatedState { to: Float -> onJump(now.chapter.startMs + (now.chapter.lengthMs * to).toLong()) }
    val passed by remember(now) { derivedStateOf { clockTime(((dragged ?: now.chapter.fractionAt(headSecondMs)) * now.chapter.lengthMs).toLong()) } }
    val left by remember(now, speed) { derivedStateOf { "-" + clockTime(((1 - (dragged ?: now.chapter.fractionAt(headSecondMs))) * now.chapter.lengthMs / speed).toLong()) } }
    val movedBy by remember(now) {
        derivedStateOf {
            dragged?.let { ((it - now.chapter.fractionAt(headSecondMs)) * now.chapter.lengthMs).toLong() / 1000 }
        }
    }
    val semanticsFraction by remember(now) {
        derivedStateOf { ((current.chapter.fractionAt(headSecondMs) * 200f).toInt() / 200f) }
    }

    Column(modifier) {
        val length = now.chapter.lengthMs
        Wave(
            displayFraction,
            moving = animateWave && now.playing && dragged == null,
            held = dragged != null,
            color = colors.wave,
            track = colors.track,
            modifier = Modifier
                .semantics {
                    contentDescription = "Place in chapter"
                    stateDescription = "$passed of ${clockTime(length)}"
                    progressBarRangeInfo = ProgressBarRangeInfo(semanticsFraction, 0f..1f)
                    setProgress { jump(it); true }
                }
                .pointerInput(Unit) {
                    val margin = 6.dp.toPx()
                    val travel = size.width - 2 * margin
                    awaitEachGesture {
                        val down = awaitFirstDown()
                        down.consume()
                        val from = fraction()
                        var moved = false
                        dragged = from
                        while (true) {
                            val change = awaitPointerEvent().changes.find { it.id == down.id }
                            if (change == null || change.isConsumed) {
                                dragged = null
                                return@awaitEachGesture
                            }
                            change.consume()
                            val by = change.position.x - down.position.x
                            if (abs(by) > 4.dp.toPx()) moved = true
                            if (moved) dragged = (from + by / travel).coerceIn(0f, 1f)
                            if (!change.pressed) break
                        }
                        jump(if (moved) dragged ?: from else ((down.position.x - margin) / travel).coerceIn(0f, 1f))
                        dragged = null
                    }
                },
        )
        Row(Modifier.fillMaxWidth().height(26.dp), Arrangement.SpaceBetween, Alignment.CenterVertically) {
            val grown by animateFloatAsState(if (dragged != null) 1.3f else 1f, tween(200), label = "time")
            Text(
                passed,
                Type.time,
                Modifier.widthIn(min = 52.dp).graphicsLayer {
                    scaleX = grown
                    scaleY = grown
                    transformOrigin = TransformOrigin(0f, 0.5f)
                },
                onColor.copy(alpha = if (dragged != null) 1f else 0.8f),
            )
            val middle = when {
                movedBy?.let { it != 0L } == true -> Middle.Moved
                undoFrom != null && dragged == null -> Middle.Undo
                else -> Middle.Chapter
            }
            AnimatedContent(
                middle,
                Modifier.weight(1f).padding(horizontal = 8.dp),
                { fadeIn(tween(160)) togetherWith fadeOut(tween(80)) using SizeTransform(clip = false) },
                Alignment.Center,
                label = "under the wave",
            ) { shown ->
                when (shown) {
                    Middle.Chapter -> Label(now.chapter.title, onColor)
                    Middle.Moved -> movedBy?.let { Label((if (it < 0) "-" else "+") + clockTime(abs(it) * 1000), onColor) }
                    Middle.Undo -> undoFrom?.let { BackTo(now, it, colors, onUndo) }
                }
            }
            Text(
                left,
                Type.time.copy(textAlign = TextAlign.End),
                Modifier.widthIn(min = 52.dp),
                onColor.copy(alpha = 0.8f),
            )
        }
    }
}

@Composable
private fun Label(text: String, color: Color) = Text(text, Type.time, color = color.copy(alpha = 0.8f), maxLines = 1)

@Composable
private fun BackTo(now: NowPlaying, from: Long, colors: BookColors, onUndo: () -> Unit) {
    val chapter = now.book.chapters.last { it.startMs <= from }
    val place = if (chapter == now.chapter) clockTime(from - chapter.startMs) else chapter.title
    // Easier to hit than it looks.
    Box(Modifier.requiredHeight(48.dp).pressable(onClick = onUndo), Alignment.Center) {
        Box(
            Modifier.background(colors.track.copy(alpha = 0.18f), CircleShape).heightIn(min = 26.dp).padding(horizontal = 11.dp),
            Alignment.Center,
        ) { Text("Back to $place", Type.time, color = colors.onField, maxLines = 1) }
    }
}

@Composable
private fun Wave(fraction: () -> Float, moving: Boolean, held: Boolean, color: Color, track: Color, modifier: Modifier) {
    // Keep State objects and read .value only inside Canvas draw phase so Wave never recomposes at 30fps.
    val clockState = frameClock(moving, calm = true)
    val swellState = animateFloatAsState(if (moving) 1f else 0f, tween(300), label = "wave")
    val gripState = animateFloatAsState(if (held) 1f else 0f, tween(200), label = "thumb")
    val line = remember { Path() }
    Canvas(modifier.calmScreen().fillMaxWidth().height(36.dp).graphicsLayer {}) {
        val clock = clockState.value
        val swell = swellState.value
        val grip = gripState.value
        val unit = density
        val middle = size.height / 2
        val end = size.width / unit
        val x = 6 + fraction() * (end - 12)
        val stroke = Stroke(4 * unit, cap = StrokeCap.Round, join = StrokeJoin.Round)

        if (swell > 0.01f) {
            line.reset()
            line.moveTo(4 * unit, middle)
            var at = 4f
            while (at <= x - 7) {
                // Flat at both ends, so the wave meets the start and the thumb cleanly.
                val height = minOf(1f, (at - 4) / 18, (x - 7 - at) / 18).coerceAtLeast(0f)
                line.lineTo(at * unit, middle + sin(at / 6.2f - clock * 3.2f) * 4.2f * swell * height * unit)
                at += 4
            }
            drawPath(line, color, style = stroke)
        } else if (x > 11f) {
            drawLine(color, Offset(4 * unit, middle), Offset((x - 7) * unit, middle), 4 * unit, StrokeCap.Round)
        }
        if (x < end - 16) {
            drawLine(
                track,
                Offset((x + 10) * unit, middle),
                Offset((end - 4) * unit, middle),
                4 * unit,
                StrokeCap.Round,
            )
        }
        val thumb = Size(5 * (1 + 0.25f * grip) * unit, 26 * (1 + 0.22f * grip) * unit)
        drawRoundRect(
            color,
            Offset(x * unit - thumb.width / 2, middle - thumb.height / 2),
            thumb,
            CornerRadius(thumb.width / 2),
        )
    }
}
