package io.github.hkvk.unabridged.ui.loading

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import io.github.hkvk.unabridged.ui.kit.frameClock

/** A short arc that turns while something is going on. With the phone's animations off it stands still. */
@Composable
fun WorkingArc(color: Color, modifier: Modifier = Modifier, size: Dp = 16.dp) {
    val seconds = frameClock(running = true)
    Canvas(modifier.size(size)) {
        val line = Stroke(2.dp.toPx(), cap = StrokeCap.Round)
        val inset = line.width / 2
        val arc = Size(this.size.width - line.width, this.size.height - line.width)
        drawArc(color.copy(alpha = 0.2f), 0f, 360f, false, Offset(inset, inset), arc, style = line)
        drawArc(color, seconds.value * 300f % 360f, 90f, false, Offset(inset, inset), arc, style = line)
    }
}
