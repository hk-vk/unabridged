package io.github.hkvk.unabridged.ui.kit

import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawWithCache
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.unit.dp
import io.github.hkvk.unabridged.theme.CardColors

private val LENGTH = 104.dp
private val GAP = 6.dp

/**
 * A cover melting into its book's colour. It is gone just above [textTop], so whatever is printed on the cover never
 * shows behind the words, however many lines they take.
 */
fun Modifier.titleFade(colors: CardColors, textTop: () -> Float): Modifier = drawWithCache {
    val end = (textTop() - GAP.toPx()).coerceIn(1f, size.height)
    val start = (end - LENGTH.toPx()).coerceAtLeast(0f)
    fun at(part: Float) = (start + (end - start) * part) / size.height
    // Slow at both ends, so neither shows as a line across the cover.
    val fade = Brush.verticalGradient(
        at(0f) to colors.field.copy(alpha = 0f),
        at(0.25f) to colors.field.copy(alpha = 0.16f),
        at(0.5f) to colors.field.copy(alpha = 0.5f),
        at(0.75f) to colors.field.copy(alpha = 0.84f),
        at(1f) to colors.field,
        1f to colors.deep,
    )
    // Through the book's own colour first, which takes the lettering of a dark cover with it instead of turning it grey.
    val melt = Brush.verticalGradient(at(-0.1f).coerceAtLeast(0f) to colors.melt.copy(alpha = 0f), at(0.55f) to colors.melt.copy(alpha = colors.melt.alpha * 0.8f))
    onDrawBehind {
        if (colors.melt.alpha > 0f) drawRect(melt)
        drawRect(fade)
    }
}
