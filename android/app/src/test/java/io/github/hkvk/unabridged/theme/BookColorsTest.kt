package io.github.hkvk.unabridged.theme

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.compositeOver
import androidx.compose.ui.graphics.toArgb
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class BookColorsTest {
    private fun image(vararg patches: Pair<Long, Int>) =
        patches.flatMap { (color, count) -> List(count) { Color(color).toArgb() } }.toIntArray()

    private fun hueOf(pixels: IntArray) = dominantColor(pixels)!!.toOklch().hue

    @Test
    fun `many shades of one colour beat a flat patch of another`() {
        val lake = image(0xFF1C6A66 to 20, 0xFF2A8580 to 20, 0xFF177A70 to 20, 0xFF4F6FA8 to 30)
        assertEquals(Color(0xFF1C6A66).toOklch().hue, hueOf(lake), 12f)
    }

    @Test
    fun `flowers on black are the colour of the flowers`() {
        assertEquals(Color(0xFFB4452F).toOklch().hue, hueOf(image(0xFF161409 to 80, 0xFFB4452F to 20)), 6f)
    }

    @Test
    fun `a grey cover has no colour, and still gets readable ones`() {
        assertNull(dominantColor(image(0xFF202020 to 40, 0xFFBBBBBB to 60)))
        assertNull(dominantColor(IntArray(10)))
        assertReads(BookColors.from(Color.Gray))
    }

    @Test
    fun `text reads on every cover's colours`() {
        val steps = (0..5).map { it / 5f }
        for (r in steps) for (g in steps) for (b in steps) assertReads(BookColors.from(Color(r, g, b)))
    }

    private fun assertReads(colors: BookColors) {
        for (surface in listOf(colors.field, colors.deep)) {
            assertTrue("$colors", contrast(colors.onField.copy(alpha = 0.68f).compositeOver(surface), surface) >= 4.5f)
            assertTrue("$colors", contrast(colors.glow, surface) >= 4.5f)
        }
        assertTrue("$colors", contrast(colors.deep, colors.light) >= 4.5f)
    }
}
