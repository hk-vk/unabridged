package io.github.hkvk.unabridged.ui.pages

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.dp

/** How much of a book was heard, from 0 to 1, as one line. */
@Composable
fun ProgressLine(done: () -> Float, filled: Color, track: Color, modifier: Modifier = Modifier) {
    Canvas(modifier.fillMaxWidth().height(4.dp)) {
        val corner = CornerRadius(size.height / 2)
        drawRoundRect(track, cornerRadius = corner)
        // Never shorter than it is high, so the start is a dot and not a sliver.
        val at = done()
        if (at > 0) drawRoundRect(filled, size = Size((size.width * at.coerceAtMost(1f)).coerceAtLeast(size.height), size.height), cornerRadius = corner)
    }
}
