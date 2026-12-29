package io.github.hkvk.unabridged.playback

import androidx.media3.common.C
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class ReconnectTest {
    @Test
    fun `tries soon at first, then less often, and gives up after some minutes`() {
        assertEquals(1_000L, retryDelayMs(1))
        assertEquals(10_000L, retryDelayMs(20))
        val waits = generateSequence(1) { it + 1 }.map(::retryDelayMs).takeWhile { it != C.TIME_UNSET }.sum()
        assertTrue("$waits", waits in 240_000L..360_000L)
    }
}
