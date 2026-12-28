package io.github.hkvk.unabridged.ui.kit

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class CalmFrameTest {
    @Test
    fun `whoever waits, from any frame, waits for the same moment`() {
        val frame = 1_000_000_000L / 120
        val moments = (0L until 4).map { val at = it * frame; at / 1_000_000 + msToCalmStep(at) }
        assertTrue("$moments", moments.max() - moments.min() <= 1)
    }

    @Test
    fun `draws about 30 frames a second on any screen`() {
        for (rate in listOf(60, 90, 120)) {
            val frame = 1_000_000_000L / rate
            var at = 5_000_000_000L
            var drawn = 0
            while (at < 15_000_000_000L) {
                val wakes = at + msToCalmStep(at) * 1_000_000
                at = (wakes + frame - 1) / frame * frame
                drawn++
            }
            assertEquals("at $rate", 300f, drawn.toFloat(), 30f)
        }
    }
}
