package io.github.hkvk.unabridged.theme

import androidx.compose.ui.graphics.Color

private class Bucket {
    var weight = 0f
    var red = 0L
    var green = 0L
    var blue = 0L
    var count = 0
}

/**
 * The characteristic colour of an image, or null if every pixel is see-through.
 *
 * Similar pixels are counted together, with colourful ones weighing more, so a
 * coloured cover beats its white border. Near-black and near-white say little.
 */
fun dominantColor(pixels: IntArray): Color? {
    val buckets = HashMap<Int, Bucket>()
    for (pixel in pixels) {
        if (pixel ushr 24 < 128) continue
        val red = pixel shr 16 and 0xff
        val green = pixel shr 8 and 0xff
        val blue = pixel and 0xff
        val (_, saturation, lightness) = Color(red, green, blue).toHsl()
        val key = (red shr 4 shl 8) or (green shr 4 shl 4) or (blue shr 4)
        buckets.getOrPut(key, ::Bucket).apply {
            weight += if (lightness in 0.08f..0.92f) 1 + saturation * 3 else 0.2f
            this.red += red
            this.green += green
            this.blue += blue
            count++
        }
    }
    val best = buckets.values.maxByOrNull { it.weight } ?: return null
    return Color((best.red / best.count).toInt(), (best.green / best.count).toInt(), (best.blue / best.count).toInt())
}
