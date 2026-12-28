package io.github.hkvk.unabridged.ui.sheet

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class SheetStateTest {
    @Test
    fun `closes past the middle, or when flicked down`() {
        assertTrue(sheetCloses(open = 0.5f, downPxPerSecond = 0f, heightPx = 1_000f))
        assertTrue(sheetCloses(open = 0.9f, downPxPerSecond = 2_000f, heightPx = 1_000f))
    }

    @Test
    fun `stays after a small pull, or when flicked back up`() {
        assertFalse(sheetCloses(open = 0.8f, downPxPerSecond = 0f, heightPx = 1_000f))
        assertFalse(sheetCloses(open = 0.5f, downPxPerSecond = -1_000f, heightPx = 1_000f))
    }
}
