package io.github.hkvk.unabridged.ui.player

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.layout
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.dp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.compose.currentStateAsState
import io.github.hkvk.unabridged.playback.NowPlaying
import io.github.hkvk.unabridged.playback.Playback
import io.github.hkvk.unabridged.theme.DockedColors
import io.github.hkvk.unabridged.theme.Type
import io.github.hkvk.unabridged.ui.dock.playerInset
import io.github.hkvk.unabridged.ui.kit.Text
import io.github.hkvk.unabridged.ui.kit.part
import io.github.hkvk.unabridged.ui.kit.pressable
import kotlin.math.roundToInt

// What the cover, the sound bars and the button take from the docked player's width.
private const val TEXT_LEFT = 62f
private const val BUTTON_ROOM = 53f
private const val BARS_ROOM = SOUND_BARS_WIDTH + 12

/** The player in the dock. Its cover is [PlayerCover], which it shares with the full player. */
@Composable
fun MiniPlayer(
    now: NowPlaying,
    playback: Playback,
    colors: DockedColors,
    docked: () -> Rect,
    shrunk: () -> Float,
    motion: PlayerMotion,
) {
    val shrinks by rememberUpdatedState(shrunk)
    Box(
        Modifier.placeAt(docked)
            .graphicsLayer {
                // Rises with the cover, and is gone before the cover grows into it.
                translationY = -motion.open * docked().top * density
                alpha = 1 - part(motion.open, 0f, 0.14f)
            }
            .clickable(null, null, onClickLabel = "Open player") { motion.go(PLAYER) },
    ) {
        Column(
            Modifier.align(Alignment.CenterStart)
                .layout { measurable, _ ->
                    // As wide as unfolded, all the way. Measuring it narrower would move the "…" at every step.
                    val room = docked().width + 2 * playerInset(shrunk()) - TEXT_LEFT - BARS_ROOM - BUTTON_ROOM
                    val placed = measurable.measure(Constraints(maxWidth = room.coerceAtLeast(0f).dp.roundToPx()))
                    layout(placed.width, placed.height) { placed.place(TEXT_LEFT.dp.roundToPx(), 0) }
                }
                .fadedPast { docked().width - TEXT_LEFT - BUTTON_ROOM },
        ) {
            Text(now.book.title, Type.miniTitle, color = colors.text, maxLines = 1)
            Text(
                now.problem ?: now.chapter.title,
                Type.caption,
                Modifier.graphicsLayer { alpha = 0.76f },
                colors.text,
                maxLines = 1,
            )
        }
        val lifecycleState by LocalLifecycleOwner.current.lifecycle.currentStateAsState()
        val showsBars by remember(motion) { derivedStateOf { motion.open < 0.14f && shrinks() < 0.25f } }
        val barsPlaying = now.playing && !now.loading && showsBars && lifecycleState.isAtLeast(Lifecycle.State.STARTED)
        DisposableEffect(playback, barsPlaying) {
            playback.levels.active = barsPlaying
            onDispose { playback.levels.active = false }
        }
        SoundBars(
            barsPlaying,
            colors.bars,
            playback::levelAgo,
            Modifier.align(Alignment.CenterStart).graphicsLayer {
                alpha = 1 - part(shrunk(), 0f, 0.25f)
                translationX = (docked().width - BUTTON_ROOM - SOUND_BARS_WIDTH) * density
            },
        )
        Box(
            Modifier.align(Alignment.CenterEnd).padding(end = 7.dp)
                .pressable(if (now.playing) "Pause" else "Play", onClick = playback::toggle).size(46.dp),
            Alignment.Center,
        ) { PlayPauseIcon(now.playing, now.loading, colors.text, 23.dp) }
    }
}

/** Fades out over the last bit before [edge], in dp, when there is more than fits. */
internal fun Modifier.fadedPast(edge: () -> Float) = graphicsLayer { compositingStrategy = CompositingStrategy.Offscreen }.drawWithContent {
    drawContent()
    val end = edge() * density
    if (size.width > end) {
        drawRect(Brush.horizontalGradient(listOf(Color.Black, Color.Transparent), end - 20 * density, end), blendMode = BlendMode.DstIn)
    }
}

/** Puts a view exactly where [bounds] says, in dp, without recomposing as it moves. */
fun Modifier.placeAt(bounds: () -> Rect) = layout { measurable, _ ->
    val at = bounds()
    val placed = measurable.measure(Constraints.fixed(at.width.dp.roundToPx(), at.height.dp.roundToPx()))
    layout(placed.width, placed.height) { placed.place((at.left * density).roundToInt(), (at.top * density).roundToInt()) }
}
