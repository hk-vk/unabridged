package io.github.hkvk.unabridged.ui.pages

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.runtime.Composable
import androidx.compose.runtime.key
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import io.github.hkvk.unabridged.book.Listing
import io.github.hkvk.unabridged.theme.LocalPageColors
import io.github.hkvk.unabridged.ui.kit.arriving
import io.github.hkvk.unabridged.ui.kit.rememberCoverColors
import kotlin.math.abs
import kotlin.math.roundToInt

/** The colours of the front card's cover, spread softly behind the top of every page. */
@Composable
fun Ambience(books: List<Listing>, front: () -> Float) {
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
        books.forEachIndexed { index, book ->
            key(book.id) { Glow(book) { 1 - abs(index - front()) } }
        }
    }
}

@Composable
private fun Glow(book: Listing, strength: () -> Float) {
    val picture = rememberCoverColors(book.id)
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
