package io.github.hkvk.unabridged.ui.player

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class SoundBarsTest {
    @Test
    fun `a bar rises faster than it falls`() = assertTrue(follow(0f, 1f, 50f) > 1 - follow(1f, 0f, 50f))

    @Test
    fun `a bar moves the same at any frame rate`() =
        assertEquals(follow(0f, 1f, 16f), follow(follow(0f, 1f, 8f), 1f, 8f), 0.0001f)
}
