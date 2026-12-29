package io.github.hkvk.unabridged.ui.readalong

import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.clipRect
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.text.drawText
import io.github.hkvk.unabridged.readalong.engine.TimedLine
import kotlin.math.floor

/** A word takes at least this long to light up. */
private const val SHORTEST_MS = 180f

/** The light moves as it would on average this long around each moment, so it doesn't stop between words. */
private const val STEADY_MS = 150L

/** Letters behind the light's edge that still glow, and ahead of it that already do. */
private const val GLOW_BEHIND = 18f
private const val GLOW_AHEAD = 7f

/** How far into a line the voice is, in letters. */
class WordLight(private val line: TimedLine) {
    private val starts = line.words.runningFold(0) { at, word -> at + word.text.length + 1 }

    fun edgeAt(ms: Long): Float = (reached(ms - STEADY_MS) + reached(ms) + reached(ms + STEADY_MS)) / 3

    /** The end of the word being spoken, for phones with animations off. */
    fun wordEndAt(ms: Long): Float {
        val word = line.wordAt(ms)
        return if (word < 0) 0f else endOf(word)
    }

    private fun reached(ms: Long): Float {
        val index = line.wordAt(ms)
        if (index < 0) return 0f
        val word = line.words[index]
        val spoken = (ms - word.startMs) / (word.endMs - word.startMs).toFloat().coerceAtLeast(SHORTEST_MS)
        return starts[index] + spoken.coerceIn(0f, 1f) * word.text.length
    }

    private fun endOf(word: Int) = (starts[word] + line.words[word].text.length).toFloat()
}

/** Draws a line whose letters are lit up to [edge], with the newest of them in [glow]. */
fun DrawScope.drawLit(layout: TextLayoutResult, edge: Float, lit: Color, glow: Color, unlit: Color) {
    val rows = layout.lineCount
    if (rows == 0) return
    val glowStart = edge - GLOW_BEHIND
    val glowEnd = edge + GLOW_AHEAD
    // Fast-path: all rows fully lit or fully unlit in a single drawText call.
    if (layout.getLineEnd(rows - 1, visibleEnd = true) <= glowStart) {
        drawText(layout, color = lit, topLeft = Offset.Zero)
        return
    }
    if (layout.getLineStart(0) >= glowEnd) {
        drawText(layout, color = unlit, topLeft = Offset.Zero)
        return
    }
    fun colorAt(letter: Float): Color {
        val past = letter - edge
        return if (past < 0) lerp(glow, lit, (-past / GLOW_BEHIND).coerceAtMost(1f)) else lerp(glow, unlit, (past / GLOW_AHEAD).coerceAtMost(1f))
    }
    var firstGlow = rows
    var lastGlow = -1
    for (row in 0 until rows) {
        val from = layout.getLineStart(row)
        val to = layout.getLineEnd(row, visibleEnd = true)
        if (to > glowStart && from < glowEnd) {
            if (firstGlow == rows) firstGlow = row
            lastGlow = row
        }
    }
    // Batch all fully-lit rows above the glow into one drawText call.
    if (firstGlow > 0) {
        val litBottom = layout.getLineBottom(firstGlow - 1)
        clipRect(left = -size.width, right = size.width * 2, top = 0f, bottom = litBottom) {
            drawText(layout, color = lit, topLeft = Offset.Zero)
        }
    }
    // Draw only the 1–2 rows intersecting the glow band with a horizontal gradient.
    if (lastGlow >= firstGlow) {
        for (row in firstGlow..lastGlow) {
            val from = layout.getLineStart(row)
            val to = layout.getLineEnd(row, visibleEnd = true)
            val left = layout.getLineLeft(row)
            val width = layout.getLineRight(row) - left
            if (width <= 0f) continue
            val top = layout.getLineTop(row)
            val bottom = layout.getLineBottom(row)
            clipRect(left = -size.width, right = size.width * 2, top = top, bottom = bottom) {
                val f = from.toFloat()
                val t = to.toFloat()
                fun stop(letter: Float): Pair<Float, Color> {
                    val at = letter.coerceIn(f, t)
                    return ((layout.xOf(at, to) - left) / width).coerceIn(0f, 1f) to colorAt(at)
                }
                val brush = Brush.horizontalGradient(
                    stop(f), stop(glowStart), stop(edge), stop(glowEnd), stop(t),
                    startX = left, endX = left + width,
                )
                drawText(layout, brush, Offset.Zero)
            }
        }
    }
    // Batch all fully-unlit rows below the glow into one drawText call.
    val firstUnlit = if (lastGlow >= 0) lastGlow + 1 else firstGlow
    if (firstUnlit < rows) {
        val unlitTop = layout.getLineTop(firstUnlit)
        clipRect(left = -size.width, right = size.width * 2, top = unlitTop, bottom = size.height) {
            drawText(layout, color = unlit, topLeft = Offset.Zero)
        }
    }
}

/** Where [letter] is in the row that ends before [rowEnd]. */
private fun TextLayoutResult.xOf(letter: Float, rowEnd: Int): Float {
    val whole = floor(letter).toInt()
    // The place after a row's last letter counts as the start of the next row.
    fun edge(at: Int) = if (at >= rowEnd) getLineRight(getLineForOffset(rowEnd - 1)) else getHorizontalPosition(at, usePrimaryDirection = true)
    val from = edge(whole)
    return from + (edge(whole + 1) - from) * (letter - whole)
}
