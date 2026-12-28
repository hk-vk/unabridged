package io.github.hkvk.unabridged.theme

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.compositeOver
import io.github.hkvk.unabridged.ui.dock.chosenPill
import io.github.hkvk.unabridged.ui.player.DOCKED_SOLID
import org.junit.Assert.assertTrue
import org.junit.Test

class GlassLookTest {
    private val steps = (0..5).map { it / 5f }
    private val anything = steps.flatMap { r -> steps.flatMap { g -> steps.map { b -> Color(r, g, b) } } }

    @Test
    fun `labels read over any colour in light and dark`() {
        for ((page, look) in listOf(LightPage to LightGlass, DarkPage to DarkGlass)) {
            for (behind in anything) {
                val glass = look.over(behind, page.glass)
                assertReads(page.ink, glass, behind)
                assertReads(page.accent, chosenPill(page).compositeOver(glass), behind)
            }
        }
    }

    @Test
    fun `the docked player reads over any colour`() {
        for (cover in anything) {
            val book = BookColors.from(cover)
            for (behind in listOf(Color.White, Color.Black, Color.Yellow, Color.Cyan)) for (dark in listOf(true, false)) {
                val look = if (dark) DarkGlass else LightGlass
                val small = book.docked(dark)
                val surface = small.field.copy(alpha = DOCKED_SOLID).compositeOver(look.copy(tint = 0f).over(behind, Color.Black))
                assertReads(small.text.copy(alpha = 0.76f).compositeOver(surface), surface, behind)
            }
        }
    }

    private fun assertReads(text: Color, surface: Color, behind: Color) {
        val ratio = contrast(text, surface)
        assertTrue("$ratio over $behind", ratio >= 4.5f)
    }
}
