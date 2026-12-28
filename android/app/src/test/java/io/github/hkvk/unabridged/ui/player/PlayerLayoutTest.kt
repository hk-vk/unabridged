package io.github.hkvk.unabridged.ui.player

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class PlayerLayoutTest {
    private fun layout(width: Float, height: Float, fontScale: Float = 1f, hasText: Boolean = false) =
        playerLayout(width, height, topInset = 40f, bottomInset = 24f, fontScale, hasText)

    @Test
    fun `nothing overlaps or leaves the screen on phones, tablets and large text`() {
        for ((width, height) in listOf(320f to 568f, 347f to 754f, 412f to 915f, 800f to 1280f)) {
            for (fontScale in listOf(1f, 1.3f, 2f)) {
                val it = layout(width, height, fontScale)
                val tops = listOf(it.titleTop, it.scrubTop, it.controlsTop, it.toolsTop)
                assertEquals("$width x $height at $fontScale", tops.sorted(), tops)
                assertTrue("$width x $height at $fontScale", it.toolsTop + 48 <= height)
            }
        }
    }

    @Test
    fun `a phone on its side puts the cover beside the controls`() {
        assertTrue(layout(800f, 360f).sideBySide)
        assertFalse(layout(360f, 790f).sideBySide)
    }

    @Test
    fun `read along peeks out only when there is text`() {
        assertTrue(layout(360f, 790f, hasText = true).panelTop < 790 - 90)
        assertTrue(layout(360f, 790f, hasText = true).readTravel > 0)
    }
}
