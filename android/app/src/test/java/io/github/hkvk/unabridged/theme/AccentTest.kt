package io.github.hkvk.unabridged.theme

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class AccentTest {
    @Test
    fun `every accent can be read on both pages`() {
        for (accent in Accent.entries) for (page in listOf(LightPage, DarkPage)) {
            assertTrue("$accent", contrast(page.wearing(accent).accent, page.page) >= 4.5f)
        }
    }

    @Test
    fun `the usual one is what the pages come with`() {
        for (page in listOf(LightPage, DarkPage)) assertEquals(page, page.wearing(Accent.Ember))
    }
}
