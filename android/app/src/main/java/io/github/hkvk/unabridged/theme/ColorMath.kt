package io.github.hkvk.unabridged.theme

import androidx.compose.ui.graphics.Color
import kotlin.math.PI
import kotlin.math.atan2
import kotlin.math.cbrt
import kotlin.math.cos
import kotlin.math.hypot
import kotlin.math.max
import kotlin.math.min
import kotlin.math.pow
import kotlin.math.sin

/** Hue in degrees, saturation and lightness from 0 to 1. */
data class Hsl(val hue: Float, val saturation: Float, val lightness: Float)

fun Color.toHsl(): Hsl {
    val high = max(red, max(green, blue))
    val low = min(red, min(green, blue))
    val spread = high - low
    val lightness = (high + low) / 2
    if (spread == 0f) return Hsl(0f, 0f, lightness)
    val saturation = spread / (if (lightness < 0.5f) high + low else 2 - high - low)
    val hue = when (high) {
        red -> (green - blue) / spread
        green -> (blue - red) / spread + 2
        else -> (red - green) / spread + 4
    }
    return Hsl((hue * 60).mod(360f), saturation, lightness)
}

/** Lightness as the eye sees it, how colourful, and hue in degrees. */
data class Oklch(val lightness: Float, val chroma: Float, val hue: Float)

fun Color.toOklch(): Oklch {
    val (r, g, b) = listOf(red, green, blue).map(::toLinear)
    val l = cbrt(0.41222146f * r + 0.53633255f * g + 0.051445995f * b)
    val m = cbrt(0.2119035f * r + 0.6806995f * g + 0.10739696f * b)
    val s = cbrt(0.08830246f * r + 0.28171885f * g + 0.6299787f * b)
    val a = 1.9779985f * l - 2.4285922f * m + 0.4505937f * s
    val bb = 0.025904037f * l + 0.78277177f * m - 0.80867577f * s
    val hue = (atan2(bb, a) * 180 / PI.toFloat()).mod(360f)
    return Oklch(0.21045426f * l + 0.7936178f * m - 0.004072047f * s, hypot(a, bb), hue)
}

/** Colour the screen can't show is brought down to what it can. */
fun Oklch.toColor(): Color {
    var fitting = chroma
    while (fitting > 0 && linearRgb(fitting).any { it !in -0.001f..1.001f }) fitting -= 0.004f
    val (r, g, b) = linearRgb(max(fitting, 0f)).map { fromLinear(it.coerceIn(0f, 1f)).coerceIn(0f, 1f) }
    return Color(r, g, b)
}

private fun Oklch.linearRgb(chroma: Float): List<Float> {
    val angle = hue * PI.toFloat() / 180
    val a = chroma * cos(angle)
    val b = chroma * sin(angle)
    val l = (lightness + 0.39633778f * a + 0.21580376f * b).pow(3)
    val m = (lightness - 0.105561346f * a - 0.06385417f * b).pow(3)
    val s = (lightness - 0.08948418f * a - 1.2914855f * b).pow(3)
    return listOf(
        4.0767417f * l - 3.3077116f * m + 0.23096994f * s,
        -1.268438f * l + 2.6097574f * m - 0.3413194f * s,
        -0.0041960863f * l - 0.7034186f * m + 1.7076147f * s,
    )
}

/** The WCAG contrast ratio, from 1 to 21. */
fun contrast(a: Color, b: Color): Float {
    val (la, lb) = luminance(a) to luminance(b)
    return (max(la, lb) + 0.05f) / (min(la, lb) + 0.05f)
}

private fun luminance(color: Color) =
    0.2126f * toLinear(color.red) + 0.7152f * toLinear(color.green) + 0.0722f * toLinear(color.blue)

private fun toLinear(v: Float) = if (v <= 0.04045f) v / 12.92f else ((v + 0.055f) / 1.055f).pow(2.4f)

private fun fromLinear(v: Float) = if (v <= 0.0031308f) v * 12.92f else 1.055f * v.pow(1 / 2.4f) - 0.055f
