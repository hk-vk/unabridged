package io.github.hkvk.unabridged.ui.player

import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color

private const val BARS = 19
private const val BAR_MS = 55f

// The design draws on a grid 228 wide and 96 high.
private const val GRID_WIDTH = 228f
private const val STEP = 12f
private const val BAR_WIDTH = 6f

/**
 * The last second of sound, sliding left as it plays. [levelAgo] gives the
 * loudness some milliseconds before now, [positionMs] keeps the bars in step.
 */
@Composable
fun SoundBars(
    playing: Boolean,
    speed: Float,
    color: Color,
    positionMs: () -> Long,
    levelAgo: (Long) -> Float,
    modifier: Modifier = Modifier,
) {
    val strength by animateFloatAsState(if (playing) 1f else 0f, tween(if (playing) 120 else 400), label = "sound bars")
    Canvas(modifier) {
        val unit = size.width / GRID_WIDTH
        val barMs = BAR_MS * speed
        val into = (positionMs() / barMs).mod(1f)
        for (i in 0..BARS) {
            val x = (i - into) * STEP + 2
            val level = if (strength == 0f) 0f else levelAgo(((BARS - i + into) * barMs).toLong()) * strength
            val height = (6 + level * 82) * unit
            val fade = minOf(1f, (x + 4) / 50, (GRID_WIDTH - x) / 14)
            if (fade <= 0) continue
            drawRoundRect(
                color,
                Offset(x * unit, (size.height - height) / 2),
                Size(BAR_WIDTH * unit, height),
                CornerRadius(BAR_WIDTH / 2 * unit),
                alpha = fade,
            )
        }
    }
}
