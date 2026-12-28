package io.github.hkvk.unabridged.theme

import androidx.compose.runtime.Immutable
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.compositeOver
import androidx.compose.ui.graphics.lerp

/**
 * The colours a book's card and player draw with, all from its cover. The rules
 * are the desktop app's: crates/ui/src/theme/book.rs.
 */
@Immutable
data class BookColors(
    /** Top and bottom of the background. */
    val field: Color,
    val deep: Color,
    /** Text on the background. */
    val onField: Color,
    /** The book's own hue, lifted to light: sound bars and spoken words. */
    val glow: Color,
) {
    /** The solid play button, filled progress and the chosen row in a sheet. */
    val light: Color = lerp(glow, Color.White, 0.45f)

    /** Sheets and the read-along panel: one shade lighter than the background. */
    val panel: Color = lerp(field, Color.White, 0.08f)

    companion object {
        fun from(cover: Color): BookColors {
            val (hue, coverSaturation) = cover.toHsl()
            val saturation = coverSaturation.coerceIn(0.08f, 0.42f)
            val onField = Color.hsl(hue, 0.2f, 0.95f)
            val muted = onField.copy(alpha = 0.68f)

            // Darken until the weakest text clears AA on the lighter end.
            var lightness = 0.2f
            var field = Color.hsl(hue, saturation, lightness)
            while (contrast(muted.compositeOver(field), field) < 4.5f && lightness > 0.02f) {
                lightness -= 0.02f
                field = Color.hsl(hue, saturation, lightness)
            }
            val deep = Color.hsl(hue, saturation, minOf(0.13f, lightness * 0.13f / 0.2f))
            return BookColors(field, deep, onField, glowOn(field))
        }

        private fun glowOn(field: Color): Color {
            val (_, fieldChroma, fieldHue) = field.toOklch()
            // Nearly grey has no hue worth lifting, so it gets gold.
            val hue = if (fieldChroma < 0.016f) 88f else fieldHue
            // Yellow-green looks sickly on a dark field; lean to gold or leaf.
            val kind = when (hue) {
                in 100f..<120f -> 98f
                in 120f..<145f -> 147f
                else -> hue
            }
            return Oklch(0.87f, (fieldChroma * 1.8f).coerceIn(0.095f, 0.145f) * 0.8f, kind).toColor()
        }
    }
}
