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
        for (r in steps) for (g in steps) for (b in steps) {
            val book = BookColors.from(Color(r, g, b))
            assertReads(book)
            val card = book.card(onDark = false)
            for (surface in listOf(card.field, card.deep)) {
                assertTrue("$card", contrast(card.text.copy(alpha = 0.84f).compositeOver(surface), surface) >= 4.5f)
                assertTrue("$card", contrast(card.button, surface) >= 3f)
            }
            assertTrue("$card", contrast(card.onButton, card.button) >= 4.5f)
            val player = book.player(onDark = false)
            for (surface in listOf(player.field, player.deep, player.panel)) {
                assertTrue("$player", contrast(player.onField.copy(alpha = 0.8f).compositeOver(surface), surface) >= 4.5f)
                assertTrue("$player", contrast(player.glow, surface) >= 4.5f)
                assertTrue("$player", contrast(player.wave, surface) >= 3f)
            }
            assertTrue("$player", contrast(player.onLight, player.light) >= 4.5f)
        }
    }

    @Test
    fun `cards and the docked player are all pale on a light page and all dark on a dark one`() {
        for (cover in listOf(0xFFFDC72E, 0xFF000000, 0xFF101830, 0xFFFFFFFF, 0xFFB4452F)) {
            val book = BookColors.from(Color(cover))
            for (field in listOf(book.card(onDark = false).field, book.docked(false).field, book.player(false).field, book.player(false).panel)) assertTrue(field.toOklch().lightness > 0.8f)
            for (field in listOf(book.card(onDark = true).field, book.docked(true).field, book.player(true).field)) assertTrue(field.toOklch().lightness < 0.4f)
        }
    }

    @Test
    fun `yellow turns amber in the dark, and green stays green`() {
        assertTrue(BookColors.from(Color(0xFFFFEE1F)).field.toOklch().hue < 80f)
        assertEquals(Color(0xFF3F7A3A).toOklch().hue, BookColors.from(Color(0xFF3F7A3A)).field.toOklch().hue, 4f)
    }

    @Test
    fun `a glow keeps to its cover's own family of colour`() {
        val gold = dominantColor(image(0xFFFDC72E to 70, 0xFF3FB5D8 to 20, 0xFF111111 to 10))!!
        val mud = image(0xFF8FA07A to 1, 0xFF3FB5D8 to 1, 0xFFFDC72E to 1)
        for (pixel in inOneFamily(mud, gold)) {
            val (_, chroma, hue) = Color(pixel).toOklch()
            assertEquals(darkHue(gold.toOklch().hue), hue, 35f)
            assertTrue(chroma > 0.05f)
        }
    }

    private fun assertReads(colors: BookColors) {
        for (surface in listOf(colors.field, colors.deep)) {
            assertTrue("$colors", contrast(colors.onField.copy(alpha = 0.68f).compositeOver(surface), surface) >= 4.5f)
            assertTrue("$colors", contrast(colors.glow, surface) >= 4.5f)
        }
        assertTrue("$colors", contrast(colors.deep, colors.light) >= 4.5f)
    }
}
