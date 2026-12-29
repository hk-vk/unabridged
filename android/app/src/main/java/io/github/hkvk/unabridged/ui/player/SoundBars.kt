package io.github.hkvk.unabridged.ui.player

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.unit.dp
import io.github.hkvk.unabridged.ui.kit.animationsOn
import io.github.hkvk.unabridged.ui.kit.calmFrame
import io.github.hkvk.unabridged.ui.kit.calmScreen
import io.github.hkvk.unabridged.ui.kit.lerp
import kotlin.math.exp

const val SOUND_BARS_WIDTH = 21f
private const val HEIGHT = 18f
private const val BAR = 3f
private const val STEP = 6f

/** How much of the loudness each bar shows, and how far it trails behind the voice. */
private val shares = floatArrayOf(0.6f, 1f, 0.8f, 0.5f)
private val trailMs = longArrayOf(60, 0, 40, 100)

private const val RISE_MS = 80f
private const val FALL_MS = 240f

/** Four bars that rise and settle with the voice, and rest as dots. [levelAgo] gives the loudness some milliseconds ago. */
@Composable
fun SoundBars(playing: Boolean, color: Color, levelAgo: (Long) -> Float, modifier: Modifier = Modifier) {
    // Mutate in-place and invalidate only the Canvas draw phase (zero per-frame allocations or recompositions).
    val heights = remember { FloatArray(shares.size) }
    val frame = remember { mutableIntStateOf(0) }
    val level by rememberUpdatedState(levelAgo)
    LaunchedEffect(playing) {
        if (!animationsOn()) {
            for (i in heights.indices) heights[i] = if (playing) shares[i] * 0.6f else 0f
            frame.intValue++
            return@LaunchedEffect
        }
        var last = withFrameNanos { it }
        while (playing || heights.any { it > 0.01f }) {
            val time = calmFrame(last)
            val ms = (time - last) / 1e6f
            last = time
            for (i in heights.indices) {
                heights[i] = follow(heights[i], if (playing) shares[i] * smoothed(level, trailMs[i]) else 0f, ms)
            }
            frame.intValue++
        }
        heights.fill(0f)
        frame.intValue++
    }
    Canvas(modifier.calmScreen().size(SOUND_BARS_WIDTH.dp, HEIGHT.dp).graphicsLayer {}) {
        frame.intValue
        for (i in heights.indices) {
            val tall = lerp(BAR, HEIGHT, heights[i]) * density
            drawRoundRect(
                color,
                Offset(i * STEP * density, (size.height - tall) / 2),
                Size(BAR * density, tall),
                CornerRadius(BAR / 2 * density),
            )
        }
    }
}

/** One measurement covers 20 ms, too short to look at by itself. */
private fun smoothed(levelAgo: (Long) -> Float, agoMs: Long): Float =
    (levelAgo(agoMs) + levelAgo(agoMs + 20) + levelAgo(agoMs + 40) + levelAgo(agoMs + 60)) / 4

/** Moves [from] towards [to] for [ms], quicker up than down, the same at any frame rate. */
fun follow(from: Float, to: Float, ms: Float): Float = to + (from - to) * exp(-ms / if (to > from) RISE_MS else FALL_MS)
