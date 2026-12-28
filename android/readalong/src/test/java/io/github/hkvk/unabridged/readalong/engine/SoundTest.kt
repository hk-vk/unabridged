package io.github.hkvk.unabridged.readalong.engine

import kotlin.math.sin
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class SoundTest {
    private fun tone(seconds: Int, quiet: IntRange = IntRange.EMPTY) =
        FloatArray(seconds * SPEECH_RATE) { if (it in quiet) 0f else 0.3f * sin(it * 0.1f) }

    @Test
    fun `ends in the pause`() {
        val pause = 27 * SPEECH_RATE..27 * SPEECH_RATE + SPEECH_RATE / 2
        assertTrue(quietestEnd(tone(30, pause)) in pause)
    }

    @Test
    fun `leaves short audio whole`() = assertEquals(5 * SPEECH_RATE, quietestEnd(tone(5)))

    @Test
    fun `tells silence from a voice`() {
        assertTrue(isSilent(FloatArray(SPEECH_RATE)))
        assertFalse(isSilent(tone(1)))
    }

    @Test
    fun `resampling keeps the length and the level`() {
        val out = Resampler(48_000).resample(FloatArray(48_000) { 0.5f })
        assertEquals(SPEECH_RATE, out.size)
        assertTrue(out.all { it in 0.499f..0.501f })
    }
}
