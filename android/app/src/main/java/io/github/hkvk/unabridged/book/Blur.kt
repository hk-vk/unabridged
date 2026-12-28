package io.github.hkvk.unabridged.book

import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.ColorMatrix
import android.graphics.ColorMatrixColorFilter
import android.graphics.Paint
import androidx.core.graphics.createBitmap
import androidx.core.graphics.scale
import io.github.hkvk.unabridged.theme.dominantColor
import io.github.hkvk.unabridged.theme.inOneFamily

private const val SIDE = 48
private const val RADIUS = 6

/**
 * A picture blurred until only its colours are left, made once in software. It
 * looks the same on every Android version and costs nothing to draw.
 */
fun blurredColors(picture: Bitmap): Bitmap = blurred(picture) { _, colors -> colors }

/** The glow a cover throws on a dark page: its [blurredColors] in one family around its main one. */
fun glowColors(picture: Bitmap): Bitmap = blurred(picture) { cover, colors -> dominantColor(cover)?.let { inOneFamily(colors, it) } ?: colors }

private fun blurred(picture: Bitmap, finish: (cover: IntArray, colors: IntArray) -> IntArray): Bitmap {
    val small = createBitmap(SIDE, SIDE)
    val vivid = Paint().apply { colorFilter = ColorMatrixColorFilter(ColorMatrix().apply { setSaturation(1.5f) }) }
    val scaled = if (picture.width == SIDE && picture.height == SIDE) picture else picture.scale(SIDE, SIDE)
    try {
        Canvas(small).drawBitmap(scaled, 0f, 0f, vivid)
    } finally {
        if (scaled !== picture) scaled.recycle()
    }
    var pixels = IntArray(SIDE * SIDE).also { small.getPixels(it, 0, SIDE, 0, 0, SIDE, SIDE) }
    val cover = pixels
    // Three box blurs each way come close to a true Gaussian. Turning the
    // picture after each pass lets one loop do rows and columns.
    repeat(6) { pixels = blurRowsAndTurn(pixels) }
    small.setPixels(finish(cover, pixels), 0, SIDE, 0, 0, SIDE, SIDE)
    return small
}

private fun blurRowsAndTurn(from: IntArray): IntArray {
    val to = IntArray(from.size)
    val count = 2 * RADIUS + 1
    for (y in 0 until SIDE) for (x in 0 until SIDE) {
        var red = 0
        var green = 0
        var blue = 0
        for (step in -RADIUS..RADIUS) {
            val pixel = from[y * SIDE + (x + step).coerceIn(0, SIDE - 1)]
            red += pixel shr 16 and 0xff
            green += pixel shr 8 and 0xff
            blue += pixel and 0xff
        }
        to[x * SIDE + y] = (0xff shl 24) or (red / count shl 16) or (green / count shl 8) or (blue / count)
    }
    return to
}
