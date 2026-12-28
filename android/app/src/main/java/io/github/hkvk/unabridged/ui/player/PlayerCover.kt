package io.github.hkvk.unabridged.ui.player

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.RoundRect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.geometry.lerp
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.clipPath
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.round
import androidx.compose.ui.unit.roundToIntSize
import androidx.compose.ui.util.lerp
import io.github.hkvk.unabridged.book.Book
import io.github.hkvk.unabridged.ui.kit.LARGE_COVER
import io.github.hkvk.unabridged.ui.kit.rememberCover
import io.github.hkvk.unabridged.ui.kit.rememberCoverColors
import kotlin.math.roundToInt

/** One cover that is the small icon in the dock, the wide one in the player and the small square in read along. */
@Composable
fun PlayerCover(book: Book, motion: PlayerMotion, layout: PlayerLayout, docked: () -> Rect) {
    val cover = rememberCover(book.id, LARGE_COVER)
    val colors = rememberCoverColors(book.id)
    Canvas(Modifier.fillMaxSize().graphicsLayer { compositingStrategy = CompositingStrategy.Offscreen }) {
        val open = motion.open
        val reading = motion.reading
        if (colors != null && !layout.sideBySide) drawGlowBehind(colors, open * (0.75f - reading * 0.75f), layout)
    }
    Canvas(Modifier.fillMaxSize().graphicsLayer { compositingStrategy = CompositingStrategy.Offscreen }) {
        if (cover == null) return@Canvas
        val open = motion.open
        val reading = motion.reading
        val at = lerp(lerp(dockedCover(docked()), layout.cover, open), layout.readingCover, reading).inPx(density)
        val corner = lerp((1 - open) * at.width / 4, if (layout.sideBySide) 0f else 10 * density, reading)
        val shape = Path().apply { addRoundRect(RoundRect(at, CornerRadius(corner))) }
        clipPath(shape) { drawCropped(cover, at) }

        // The open player has no edge between the cover and the background.
        val edge = Color.Black.copy(alpha = (1 - open + reading).coerceIn(0f, 1f))
        val fade = if (layout.sideBySide) {
            Brush.horizontalGradient(0f to Color.Black, 0.7f to Color.Black, 1f to edge, startX = at.left, endX = at.right)
        } else {
            Brush.verticalGradient(0f to edge, 0.14f to Color.Black, 0.66f to Color.Black, 1f to edge, startY = at.top, endY = at.bottom)
        }
        drawRect(fade, at.topLeft, at.size, blendMode = BlendMode.DstIn)
    }
}

/** The cover's own colours in the strip above it. They fade out well before the controls. */
private fun DrawScope.drawGlowBehind(colors: ImageBitmap, alpha: Float, layout: PlayerLayout) {
    if (alpha <= 0) return
    val area = Size(size.width, layout.cover.bottom * 0.83f * density)
    drawImage(
        colors,
        dstOffset = IntOffset((-size.width / 6).roundToInt(), (-area.height / 4).roundToInt()),
        dstSize = IntSize((size.width * 4 / 3).roundToInt(), (area.height * 5 / 4).roundToInt()),
        alpha = alpha,
    )
    drawRect(
        Brush.verticalGradient(0.3f to Color.Black, 1f to Color.Transparent, endY = area.height),
        size = size,
        blendMode = BlendMode.DstIn,
    )
}

private fun DrawScope.drawCropped(image: ImageBitmap, into: Rect) {
    val scale = maxOf(into.width / image.width, into.height / image.height)
    val shown = Size(into.width / scale, into.height / scale)
    val from = Offset((image.width - shown.width) / 2, (image.height - shown.height) / 2)
    drawImage(
        image,
        from.round(), shown.roundToIntSize(),
        into.topLeft.round(), into.size.roundToIntSize(),
    )
}

fun Rect.inPx(density: Float) = Rect(left * density, top * density, right * density, bottom * density)
