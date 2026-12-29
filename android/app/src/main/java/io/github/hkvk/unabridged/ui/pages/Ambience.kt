package io.github.hkvk.unabridged.ui.pages

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.runtime.Composable
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import io.github.hkvk.unabridged.theme.LocalPageColors
import io.github.hkvk.unabridged.ui.kit.arriving
import io.github.hkvk.unabridged.ui.kit.rememberBookColors
import io.github.hkvk.unabridged.ui.kit.rememberGlow
import kotlin.math.abs
import kotlin.math.roundToInt

/** The colours of the front book's cover, spread softly behind the top of a page. */
@Composable
fun Ambience(bookIds: List<String>, front: () -> Float) {
    if (LocalPageColors.current.dark) Glows(bookIds, front) else Wash(bookIds, front)
}

/** On a light page a blurred cover shows as stains, so there it is one even colour, passing into the next book's as the deck moves. */
@Composable
private fun Wash(bookIds: List<String>, front: () -> Float) {
    if (bookIds.isEmpty()) return
    val from by remember(bookIds) { derivedStateOf { front().toInt().coerceIn(0, bookIds.lastIndex) } }
    val here = key(bookIds[from]) { rememberBookColors(bookIds[from]).wash }
    val next = (from + 1).coerceAtMost(bookIds.lastIndex).let { key(bookIds[it], "next") { rememberBookColors(bookIds[it]).wash } }
    Canvas(Modifier.fillMaxWidth().height(380.dp)) {
        val color = lerp(here, next, (front() - from).coerceIn(0f, 1f))
        drawRect(
            Brush.verticalGradient(
                0f to color,
                0.2f to color.copy(alpha = 0.92f),
                0.42f to color.copy(alpha = 0.66f),
                0.66f to color.copy(alpha = 0.3f),
                0.86f to color.copy(alpha = 0.08f),
                1f to color.copy(alpha = 0f),
            ),
        )
    }
}

@Composable
private fun Glows(bookIds: List<String>, front: () -> Float) {
    val veil = LocalPageColors.current.veil
    Box(
        Modifier.fillMaxWidth().height(300.dp)
            .graphicsLayer { compositingStrategy = CompositingStrategy.Offscreen }
            .drawWithContent {
                drawContent()
                drawRect(veil, blendMode = BlendMode.SrcAtop)
                drawRect(Brush.verticalGradient(0.15f to Color.Black, 1f to Color.Transparent), blendMode = BlendMode.DstIn)
            },
    ) {
        val current by remember(bookIds) { derivedStateOf { front().roundToInt() } }
        val start = (current - 1).coerceAtLeast(0)
        val end = (current + 1).coerceAtMost(bookIds.lastIndex)
        for (index in start..end) {
            key(bookIds[index]) { Glow(bookIds[index]) { 1 - abs(index - front()) } }
        }
    }
}

@Composable
private fun Glow(bookId: String, strength: () -> Float) {
    val picture = rememberGlow(bookId)
    val arriving = Modifier.arriving(picture)
    val colors = picture ?: return
    Canvas(arriving.fillMaxSize()) {
        val alpha = strength()
        if (alpha <= 0) return@Canvas
        drawImage(
            colors,
            dstOffset = IntOffset((-size.width / 4).roundToInt(), (-size.height / 5).roundToInt()),
            dstSize = IntSize((size.width * 1.5f).roundToInt(), (size.width * 2.1f).roundToInt()),
            alpha = alpha,
        )
    }
}
