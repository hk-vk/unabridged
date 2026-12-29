package io.github.hkvk.unabridged.ui.player

import io.github.hkvk.unabridged.ui.dock.dockLayout
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class PlayerLayoutTest {
    private fun layout(width: Float, height: Float, fontScale: Float = 1f) =
        playerLayout(width, height, topInset = 40f, bottomInset = 24f, fontScale)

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
    fun `a picture of the cover stays clear of the icons and the title`() {
        for ((width, height) in listOf(320f to 568f, 360f to 790f, 412f to 915f, 800f to 1280f, 800f to 360f)) {
            val it = layout(width, height)
            val picture = it.picture
            assertEquals(picture.width, picture.height, 0.01f)
            assertTrue("$width x $height: $picture", picture.width >= 90f && picture.top >= it.iconsTop + 47.9f && picture.left >= 0f)
            if (it.sideBySide) assertTrue(picture.right < it.left) else assertTrue(picture.bottom < it.titleTop)
        }
    }

    @Test
    fun `a phone on its side puts the cover beside the controls`() {
        assertTrue(layout(800f, 360f).sideBySide)
        assertFalse(layout(360f, 790f).sideBySide)
    }

    @Test
    fun `on its side the names have their room, and nothing under them is cut off`() {
        for ((width, height) in listOf(790f to 360f, 915f to 412f, 754f to 347f)) for (top in listOf(0f, 24f, 40f)) {
            val it = playerLayout(width, height, topInset = top, bottomInset = 16f, fontScale = 1f)
            val case = "$width x $height below $top"
            assertTrue(case, it.scrubTop - it.titleTop >= 100f)
            assertTrue(case, it.controlsTop - it.scrubTop >= 44f)
            assertTrue(case, it.toolsTop + 48 <= height)
        }
    }

    @Test
    fun `a phone on its side reads over the cover, unless there is too little room for lines`() {
        val wide = layout(800f, 360f)
        assertTrue(wide.canRead)
        assertTrue(wide.panelWidth <= wide.left)
        assertFalse(layout(320f, 480f, 2f).canRead)
    }

    @Test
    fun `the docked cover is a square icon inside the player and before its title`() {
        val player = dockLayout(360f, 790f, 24f).player(0f)
        val cover = dockedCover(player)
        assertEquals(cover.width, cover.height)
        assertTrue(cover.top > player.top && cover.bottom < player.bottom)
        assertTrue(cover.left > player.left && cover.right < player.left + 62)
    }

    @Test
    fun `read along waits below the screen until it is pulled up`() {
        assertEquals(790f, layout(360f, 790f).panelTop)
        assertTrue(layout(360f, 790f).readTravel > 0)
    }
}
