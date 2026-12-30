package io.github.hkvk.unabridged.ui.player

import androidx.compose.foundation.gestures.Orientation
import androidx.compose.foundation.gestures.draggable
import androidx.compose.foundation.gestures.rememberDraggableState
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.RoundRect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.geometry.lerp
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Outline
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.layout.layout
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.util.lerp
import com.kyant.backdrop.Backdrop
import io.github.hkvk.unabridged.playback.NowPlaying
import io.github.hkvk.unabridged.playback.Playback
import io.github.hkvk.unabridged.readalong.ReadAlongState
import io.github.hkvk.unabridged.theme.BookColors
import io.github.hkvk.unabridged.theme.LocalPageColors
import io.github.hkvk.unabridged.ui.BookActions
import io.github.hkvk.unabridged.ui.kit.bookGlass
import io.github.hkvk.unabridged.ui.kit.part
import io.github.hkvk.unabridged.ui.sheet.SheetState
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.first

/** How much of the docked player is the book's own colour. The rest is glass, enough for a hint of the page. */
internal const val DOCKED_SOLID = 0.88f

/** Lets the page underneath settle first. */
private const val BUILD_FULL_AFTER_MS = 700L

/**
 * The player in all its sizes. It is always the same view: the window onto it
 * grows from the dock to the whole screen, and the parts inside travel along.
 */
@Composable
fun NowPlayingScreen(
    now: NowPlaying,
    readAlong: ReadAlongState,
    playback: Playback,
    head: PlayHead,
    motion: PlayerMotion,
    layout: PlayerLayout,
    colors: BookColors,
    docked: () -> Rect,
    /** 0 while the dock is at rest, 1 when the player has shrunk into the tab bar. */
    shrunk: () -> Float,
    behind: Backdrop,
    sheet: SheetState,
    actions: BookActions,
) {
    val haptics = LocalHapticFeedback.current
    val drag = rememberDraggableState(motion::drag)
    val showsFull by remember { derivedStateOf { motion.open > 0f } }
    // Built while nothing moves. Building it on the way up would hold up the movement.
    var fullIsBuilt by remember { mutableStateOf(false) }
    LaunchedEffect(Unit) {
        delay(BUILD_FULL_AFTER_MS)
        snapshotFlow { motion.moving }.first { !it }
        fullIsBuilt = true
    }
    val onDark = LocalPageColors.current.dark
    val small = remember(colors, onDark) { colors.docked(onDark) }
    val full = remember(colors, onDark) { colors.player(onDark) }
    val showsMini by remember { derivedStateOf { motion.open < 0.25f } }

    Box(Modifier.fillMaxSize()) {
        if (showsMini) {
            Box(
                Modifier.placeAt(docked).graphicsLayer { alpha = (1 - motion.open * 4).coerceAtLeast(0f) }
                    .bookGlass(behind, small.field, onDark, CircleShape),
            )
        }
        Box(
            Modifier
                .fillMaxSize()
                .graphicsLayer {
                    val clipped = motion.open < 1f
                    clip = clipped
                    if (clipped) shape = Window(docked().inPx(density), motion.open, density)
                }
                .drawBehind {
                    // See-through only over the dock's glass. Past its edge the page isn't blurred.
                    val solid = minOf(1f, DOCKED_SOLID + motion.open * 5.6f)
                    // On a dark page it deepens while the small player's words leave, before the big one's arrive. On a
                    // light one the two are nearly the same, and change all the way.
                    val field = lerp(small.field, full.field, part(motion.open, 0f, if (onDark) 0.2f else 1f))
                    val top = field.copy(alpha = solid)
                    val bottom = lerp(field, full.deep, motion.open).copy(alpha = solid)
                    drawRect(Brush.verticalGradient(0.45f to top, 1f to bottom))
                }
                .draggable(
                    drag,
                    Orientation.Vertical,
                    startDragImmediately = motion.moving,
                    onDragStarted = { motion.grab() },
                    onDragStopped = { if (motion.release(it)) haptics.performHapticFeedback(HapticFeedbackType.GestureThresholdActivate) },
                ),
        ) {
            PlayerCover(now.book, motion, layout, full, docked)
            if (showsMini) MiniPlayer(now, playback, small, docked, shrunk, motion)
            if (showsFull || fullIsBuilt) {
                Box(Modifier.placedWhile { showsFull }) {
                    FullPlayer(now, readAlong, playback, head, motion, layout, full, docked, sheet, actions)
                }
            }
        }
    }
}

/** Keeps a view ready without showing it, to eyes, fingers or a screen reader, unless [shown]. */
fun Modifier.placedWhile(shown: () -> Boolean) = layout { measurable, constraints ->
    val placed = measurable.measure(constraints)
    layout(placed.width, placed.height) { if (shown()) placed.place(0, 0) }
}

/** The part of the screen the player shows through: the dock pill, growing to everything. */
private class Window(private val docked: Rect, private val open: Float, private val density: Float) : Shape {
    override fun createOutline(size: Size, layoutDirection: LayoutDirection, density: Density): Outline {
        // It reaches the sides and the bottom early, so it rises as a sheet and not as a floating box.
        val wide = part(open, 0f, 0.3f)
        val at = Rect(docked.left * (1 - wide), docked.top * (1 - open), lerp(docked.right, size.width, wide), lerp(docked.bottom, size.height, wide))
        // Fully open, the screen's own corners do the rounding.
        val corner = if (open == 1f) 0f else lerp(30f, 44f, open) * this.density
        return Outline.Rounded(RoundRect(at, CornerRadius(corner)))
    }
}
