package io.github.hkvk.unabridged.theme

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.toArgb

/** How far a glow may wander from its cover's main hue, in degrees: enough for amber beside orange. */
private const val WANDER = 15f

/** The most colour a glow holds. More looks like neon behind text. */
private const val MOST_GLOW = 0.14f

/**
 * The blurred colours of a cover made into a glow, with every hue brought close to [main]. Blurring yellow into blue
 * makes mud, and one family of colour doesn't. Light and dark stay where the cover has them.
 */
fun inOneFamily(pixels: IntArray, main: Color): IntArray {
    val (_, mainChroma, hueInLight) = main.toOklch()
    // The page dims a glow, so it needs the hue that holds up in the dark.
    val mainHue = darkHue(hueInLight)
    return IntArray(pixels.size) { i ->
        val (lightness, chroma, hue) = Color(pixels[i]).toOklch()
        val away = (hue - mainHue + 180).mod(360f) - 180
        // Where opposite colours met there is hardly any left, so some is given back.
        val kept = chroma.coerceIn(mainChroma * 1.25f, MOST_GLOW)
        Oklch(lightness, kept, (mainHue + away.coerceIn(-WANDER, WANDER)).mod(360f)).toColor().toArgb()
    }
}
