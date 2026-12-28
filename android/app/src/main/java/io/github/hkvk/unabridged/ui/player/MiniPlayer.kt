package io.github.hkvk.unabridged.ui.player

import androidx.compose.animation.core.CubicBezierEasing
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.layout
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.dp
import androidx.compose.ui.util.lerp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.github.hkvk.unabridged.app
import io.github.hkvk.unabridged.playback.NowPlaying
import io.github.hkvk.unabridged.playback.Playback
import io.github.hkvk.unabridged.theme.BookColors
import io.github.hkvk.unabridged.theme.Type
import io.github.hkvk.unabridged.ui.kit.Text
import io.github.hkvk.unabridged.ui.kit.pressable
import kotlin.math.roundToInt

private val SlideUnder = CubicBezierEasing(0.4f, 0f, 0.6f, 1f)

/** The player in the dock. Its cover is [PlayerCover], which it shares with the full player. */
@Composable
fun MiniPlayer(
    now: NowPlaying,
    playback: Playback,
    head: PlayHead,
    colors: BookColors,
    docked: () -> Rect,
    shrunk: () -> Float,
    motion: PlayerMotion,
) {
    val speed by LocalContext.current.app.settings.speed.collectAsStateWithLifecycle()
    Box(
        Modifier.placeAt(docked).graphicsLayer { alpha = (1 - motion.open * 5).coerceAtLeast(0f) }
            .clickable(null, null, onClickLabel = "Open player") { motion.go(PLAYER) },
    ) {
        Column(
            Modifier.align(Alignment.CenterStart).layout { measurable, constraints ->
                // Leaves room for the sound bars until they slide under the title.
                val room = 62 + 53 + lerp(66f, 0f, shrunk())
                val placed = measurable.measure(Constraints(maxWidth = (constraints.maxWidth - room.dp.roundToPx()).coerceAtLeast(0)))
                layout(placed.width, placed.height) { placed.place(62.dp.roundToPx(), 0) }
            },
        ) {
            Text(now.book.title, Type.miniTitle, color = colors.onField, maxLines = 1)
            Text(
                now.problem ?: now.chapter.title,
                Type.caption,
                Modifier.graphicsLayer { alpha = (0.76f - shrunk() * 2).coerceAtLeast(0f) },
                colors.onField,
                maxLines = 1,
            )
        }
        SoundBars(
            now.playing,
            speed,
            colors.glow,
            head::positionMs,
            playback::levelAgo,
            Modifier.size(76.dp, 32.dp).graphicsLayer {
                // They drop below the title before they slide under it, so they never cross it.
                val drop = (shrunk() / 0.35f).coerceAtMost(1f)
                val slide = SlideUnder.transform(((shrunk() - 0.25f) / 0.75f).coerceAtLeast(0f))
                transformOrigin = TransformOrigin(0f, 0.5f)
                translationX = lerp(docked().width - 108, 62f, slide) * density
                translationY = (14 + 12 * drop) * density
                scaleX = 0.74f + 0.3f * slide
                scaleY = 1 - 0.5f * drop
            },
        )
        Box(
            Modifier.align(Alignment.CenterEnd).padding(end = 7.dp)
                .pressable(if (now.playing) "Pause" else "Play", onClick = playback::toggle).size(46.dp),
            Alignment.Center,
        ) { PlayPauseIcon(now.playing, now.loading, colors.onField, 23.dp) }
    }
}

/** Puts a view exactly where [bounds] says, in dp, without recomposing as it moves. */
fun Modifier.placeAt(bounds: () -> Rect) = layout { measurable, _ ->
    val at = bounds()
    val placed = measurable.measure(Constraints.fixed(at.width.dp.roundToPx(), at.height.dp.roundToPx()))
    layout(placed.width, placed.height) { placed.place((at.left * density).roundToInt(), (at.top * density).roundToInt()) }
}
