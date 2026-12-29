package io.github.hkvk.unabridged.theme

import androidx.compose.ui.graphics.Color
import kotlin.math.abs
import kotlin.math.exp

/** Hues are counted in steps of this many degrees. */
private const val STEP = 5
private const val STEPS = 360 / STEP

/** How far apart hues still pass for one colour, in degrees. */
private const val SPREAD = 14f
private const val SAME_COLOR = 28f

/** Under this share of colourful pixels a cover counts as grey. */
private const val LEAST_COLOR = 0.02f

/** From this share on, a colour counts in full. */
private const val ENOUGH_COLOR = 0.12f

/**
 * The colour someone would name an image by, or null when it is all but grey.
 *
 * Shades of one hue count together, so a lake of many teals beats the one flat patch beside it. Near-black, near-white
 * and grey say little about a cover, however much of it they fill. Only the hue and how colourful it is mean anything:
 * [BookColors] picks its own lightness.
 */
fun dominantColor(pixels: IntArray): Color? {
    val colors = pixels.filter { it ushr 24 >= 128 }.map { Color(it).toOklch() }
    if (colors.isEmpty()) return null
    val weights = colors.map { ramp(it.chroma, 0.025f, 0.10f) * ramp(it.lightness, 0.16f, 0.36f) * (1 - ramp(it.lightness, 0.90f, 0.98f)) }
    val share = weights.sum() / colors.size
    if (share < LEAST_COLOR) return null

    val hues = FloatArray(STEPS)
    colors.forEachIndexed { i, color -> hues[(color.hue / STEP).toInt() % STEPS] += weights[i] }
    val reach = (2 * SPREAD / STEP).toInt() + 3
    val peak = (0 until STEPS).maxBy { at ->
        (-reach..reach).sumOf { (hues[(at + it).mod(STEPS)] * exp(-(it * STEP) * (it * STEP) / (2 * SPREAD * SPREAD))).toDouble() }
    } * STEP + STEP / 2f

    var total = 0f
    var turn = 0f
    var chroma = 0f
    colors.forEachIndexed { i, color ->
        val away = (color.hue - peak + 180).mod(360f) - 180
        if (abs(away) > SAME_COLOR) return@forEachIndexed
        total += weights[i]
        turn += weights[i] * away
        chroma += weights[i] * color.chroma
    }
    if (total == 0f) return null
    val strength = (chroma / total * 0.75f).coerceIn(0.03f, MOST_CHROMA) * ramp(share, 0f, ENOUGH_COLOR)
    return Oklch(0.6f, strength.coerceAtLeast(LEAST_CHROMA), (peak + turn / total).mod(360f)).toColor()
}

private fun ramp(value: Float, from: Float, to: Float) = ((value - from) / (to - from)).coerceIn(0f, 1f)
