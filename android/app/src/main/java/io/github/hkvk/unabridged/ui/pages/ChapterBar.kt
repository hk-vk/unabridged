package io.github.hkvk.unabridged.ui.pages

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.clipRect
import androidx.compose.ui.unit.dp
import io.github.hkvk.unabridged.book.Book
import io.github.hkvk.unabridged.book.chapterFraction

/** The whole book as a bar with one piece for each chapter, as long as the chapter is. */
@Composable
fun ChapterBar(book: Book, positionMs: () -> Long, filled: Color, track: Color, modifier: Modifier = Modifier) {
    Canvas(modifier.fillMaxWidth().height(4.dp)) {
        val chapters = book.chapters
        // Books with very many chapters get thinner gaps, so the pieces stay wider than them.
        val gap = minOf(3.dp.toPx(), size.width / chapters.size / 3)
        val room = size.width - gap * (chapters.size - 1)
        val position = positionMs()
        var left = 0f
        chapters.forEachIndexed { index, chapter ->
            val width = room * chapter.lengthMs / book.durationMs.coerceAtLeast(1)
            val piece = Size(width, size.height)
            val corner = CornerRadius(size.height / 2)
            drawRoundRect(track, Offset(left, 0f), piece, corner)
            val done = book.chapterFraction(index, position)
            if (done > 0) clipRect(right = left + width * done) { drawRoundRect(filled, Offset(left, 0f), piece, corner) }
            left += width + gap
        }
    }
}
