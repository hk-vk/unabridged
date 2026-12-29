package io.github.hkvk.unabridged.ui.player

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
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
import androidx.compose.ui.graphics.Paint
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.clipPath
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.toPixelMap
import androidx.compose.ui.graphics.withSaveLayer
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.round
import androidx.compose.ui.unit.roundToIntSize
import androidx.compose.ui.util.lerp
import io.github.hkvk.unabridged.book.Book
import io.github.hkvk.unabridged.theme.BookColors
import io.github.hkvk.unabridged.theme.toOklch
import io.github.hkvk.unabridged.ui.kit.LARGE_COVER
import io.github.hkvk.unabridged.ui.kit.SMALL_COVER
import io.github.hkvk.unabridged.ui.kit.rememberCover
import io.github.hkvk.unabridged.ui.kit.rememberGlow
import kotlin.math.roundToInt

/** One cover that is the small icon in the dock, the wide one in the player and the small square in read along. */
@Composable
fun PlayerCover(book: Book, motion: PlayerMotion, layout: PlayerLayout, colors: BookColors, docked: () -> Rect) {
    val isOpen by remember(motion) { derivedStateOf { motion.open > 0f } }
    val showsGlow by remember(motion, layout.sideBySide) {
        derivedStateOf { !layout.sideBySide && motion.open > 0f && motion.reading < 1f }
    }
    // While docked the cover is only an icon, so reuse the small thumbnail until the player opens.
    val small = rememberCover(book.id, SMALL_COVER)
    val large = if (isOpen) rememberCover(book.id, LARGE_COVER) else null
    val cover = large ?: small
    // The icons over it are light on a dark cover, whatever the page is.
    LaunchedEffect(small) { motion.coverIsDark = small?.isDarkAbove() == true }
    if (showsGlow) {
        val glow = rememberGlow(book.id)
        // Half seen through, a dark cover would be grey on a light page.
        val strength = if (colors.dark) 0.75f else 1f
        val glowHeight = (layout.cover.bottom * 0.83f).coerceAtLeast(1f)
        Canvas(
            Modifier.fillMaxWidth().height(glowHeight.dp)
                .graphicsLayer { compositingStrategy = CompositingStrategy.Offscreen },
        ) {
            val alpha = motion.open * strength * (1 - motion.reading)
            if (glow != null && alpha > 0f) drawGlowBehind(glow, alpha)
        }
    }
    val layerPaint = remember { Paint() }
    val clip = remember { Path() }
    Canvas(Modifier.fillMaxSize()) {
        if (cover == null) return@Canvas
        val open = motion.open
        val reading = motion.reading
        val at = lerp(lerp(dockedCover(docked()), layout.cover, open), layout.readingCover, reading).inPx(density)
        val corner = lerp((1 - open) * at.width / 4, if (layout.sideBySide) 0f else 10 * density, reading)
        clip.reset()
        clip.addRoundRect(RoundRect(at, CornerRadius(corner)))

        // The open player has no edge between the cover and the background.
        val edgeAlpha = (1 - open + reading).coerceIn(0f, 1f)
        if (edgeAlpha >= 1f) {
            clipPath(clip) { drawCropped(cover, at) }
        } else {
            val edge = Color.Black.copy(alpha = edgeAlpha)
            val fade = if (layout.sideBySide) {
                Brush.horizontalGradient(0f to Color.Black, *melting(0.7f, edgeAlpha, colors.dark), startX = at.left, endX = at.right)
            } else {
                Brush.verticalGradient(0f to edge, 0.14f to Color.Black, *melting(0.66f, edgeAlpha, colors.dark), startY = at.top, endY = at.bottom)
            }
            // Keep the saveLayer size steady and inside the viewport so Skia reuses one scratch surface per animation.
            val fullCover = layout.cover.inPx(density)
            val w = maxOf(at.width, fullCover.width).coerceAtMost(size.width)
            val h = maxOf(at.height, fullCover.height).coerceAtMost(size.height)
            val left = at.left.coerceIn(0f, (size.width - w).coerceAtLeast(0f))
            val top = at.top.coerceIn(0f, (size.height - h).coerceAtLeast(0f))
            val layerBounds = Rect(left, top, left + w, top + h)
            drawContext.canvas.withSaveLayer(layerBounds, layerPaint) {
                clipPath(clip) { drawCropped(cover, at) }
                if (!colors.dark) {
                    val none = colors.melt.copy(alpha = 0f)
                    val most = colors.melt.copy(alpha = MELT * (1 - edgeAlpha))
                    val melt = if (layout.sideBySide) Brush.horizontalGradient(0.6f to none, 0.88f to most, startX = at.left, endX = at.right)
                    else Brush.verticalGradient(0.56f to none, 0.87f to most, startY = at.top, endY = at.bottom)
                    drawRect(melt, at.topLeft, at.size, blendMode = BlendMode.SrcAtop)
                }
                drawRect(fade, at.topLeft, at.size, blendMode = BlendMode.DstIn)
            }
        }
    }
}

/** How much of the book's colour the cover takes on before it is gone. */
private const val MELT = 0.6f

/** Below this a cover is dark, on Oklch's scale. */
private const val DARK_BELOW = 0.5f

/** Where the cover fades, from all of it at [from] to [least] at its edge. On a light page a straight line shows as a band. */
private fun melting(from: Float, least: Float, onDark: Boolean): Array<Pair<Float, Color>> {
    val shares = if (onDark) listOf(1f, 0f) else listOf(1f, 0.86f, 0.5f, 0.15f, 0f)
    return Array(shares.size) {
        lerp(from, 1f, it / (shares.size - 1f)) to Color.Black.copy(alpha = lerp(least, 1f, shares[it]))
    }
}

/** Whether the part behind the clock and the icons is dark. */
private fun ImageBitmap.isDarkAbove(): Boolean {
    val pixels = toPixelMap(height = (height / 6).coerceAtLeast(1))
    var sum = 0f
    var count = 0
    for (y in 0 until pixels.height step 4) for (x in 0 until pixels.width step 8) {
        sum += pixels[x, y].toOklch().lightness
        count++
    }
    return count > 0 && sum / count < DARK_BELOW
}

/** The cover's own colours in the strip above it. They fade out well before the controls. */
private fun DrawScope.drawGlowBehind(colors: ImageBitmap, alpha: Float) {
    drawImage(
        colors,
        dstOffset = IntOffset((-size.width / 6).roundToInt(), (-size.height / 4).roundToInt()),
        dstSize = IntSize((size.width * 4 / 3).roundToInt(), (size.height * 5 / 4).roundToInt()),
        alpha = alpha,
    )
    drawRect(
        Brush.verticalGradient(0.3f to Color.Black, 1f to Color.Transparent, endY = size.height),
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
