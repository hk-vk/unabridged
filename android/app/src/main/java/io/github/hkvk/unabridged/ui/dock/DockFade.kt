package io.github.hkvk.unabridged.ui.dock

import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color

private const val FADE_ABOVE = 40f

/** Lets a page sink into its own colour before it reaches the tab bar, with enough left for the glass to bend. */
fun Modifier.fadeUnderDock(layout: DockLayout, page: Color) = drawWithContent {
    drawContent()
    val start = (layout.barTop - FADE_ABOVE) * density
    val fade = Brush.verticalGradient(
        0f to page.copy(alpha = 0f),
        0.4f to page.copy(alpha = 0.35f),
        0.8f to page.copy(alpha = 0.8f),
        // Nothing is left to read under the bar.
        1f to page,
        startY = start,
        endY = (layout.barTop + DOCK_HEIGHT) * density,
    )
    drawRect(fade, topLeft = Offset(0f, start))
}
