package io.github.hkvk.unabridged.ui.player

import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.Fill
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.scale
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.Dp
import io.github.hkvk.unabridged.ui.kit.Swap
import io.github.hkvk.unabridged.ui.kit.lerp
import io.github.hkvk.unabridged.ui.loading.WorkingArc
import io.github.hkvk.unabridged.ui.loading.rememberTakingLong

/** The two halves of a play triangle, and the pause bars they turn into, on a 24-unit grid. */
private val playHalves = listOf(
    floatArrayOf(7.6f, 5.6f, 13f, 8.9f, 13f, 15.1f, 7.6f, 18.4f),
    floatArrayOf(13f, 8.9f, 18.2f, 12f, 18.2f, 12f, 13f, 15.1f),
)
private val pauseBars = listOf(
    floatArrayOf(6.9f, 5.8f, 8.7f, 5.8f, 8.7f, 18.2f, 6.9f, 18.2f),
    floatArrayOf(15.3f, 5.8f, 17.1f, 5.8f, 17.1f, 18.2f, 15.3f, 18.2f),
)

/** Nobody notices a shorter wait, and a sign that only blinks is worse than none. */
private const val WAITING_MS = 300L

/** Play or pause, or a turning arc once the book keeps the listener waiting. */
@Composable
fun PlayPauseIcon(playing: Boolean, loading: Boolean, color: Color, size: Dp) =
    if (rememberTakingLong(loading, WAITING_MS)) WorkingArc(color, Modifier.semantics { contentDescription = "Loading" }, size)
    else PlayPauseIcon(playing, color, size)

@Composable
fun PlayPauseIcon(playing: Boolean, color: Color, size: Dp, modifier: Modifier = Modifier) {
    val pause by animateFloatAsState(if (playing) 1f else 0f, tween(320, easing = Swap), label = "play or pause")
    Canvas(modifier.size(size)) {
        scale(this.size.width / 24, Offset.Zero) {
            for (half in 0..1) {
                val path = Path()
                for (corner in 0..3) {
                    val x = lerp(playHalves[half][corner * 2], pauseBars[half][corner * 2], pause)
                    val y = lerp(playHalves[half][corner * 2 + 1], pauseBars[half][corner * 2 + 1], pause)
                    if (corner == 0) path.moveTo(x, y) else path.lineTo(x, y)
                }
                path.close()
                drawPath(path, color, style = Fill)
                drawPath(path, color, style = Stroke(2.6f, cap = StrokeCap.Round, join = StrokeJoin.Round))
            }
        }
    }
}
