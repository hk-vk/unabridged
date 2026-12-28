package io.github.hkvk.unabridged.theme

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.compositeOver

/**
 * How glass changes what is behind it. Halving the contrast of a page and moving
 * it towards the glass keeps text on top readable with far less tint than
 * covering it up would take.
 */
data class GlassLook(val brightness: Float, val contrast: Float, val saturation: Float, val tint: Float) {
    /** What [behind] looks like through glass of this [color], away from the bent edge. */
    fun over(behind: Color, color: Color): Color {
        val grey = (0.213f * behind.red + 0.715f * behind.green + 0.072f * behind.blue) * (1 - saturation)
        fun calm(channel: Float) = (contrast * (grey + saturation * channel) + 0.5f - 0.5f * contrast + brightness).coerceIn(0f, 1f)
        val calmed = Color(calm(behind.red), calm(behind.green), calm(behind.blue))
        return color.copy(alpha = tint).compositeOver(calmed)
    }
}

val LightGlass = GlassLook(brightness = 0.25f, contrast = 0.5f, saturation = 1.7f, tint = 0.66f)
val DarkGlass = GlassLook(brightness = -0.25f, contrast = 0.5f, saturation = 1.7f, tint = 0.5f)
