package io.github.hkvk.unabridged.playback

import org.junit.Assert.assertEquals
import org.junit.Test

class SpeedTest {
    @Test
    fun `small steps land on the speeds with a tile`() {
        assertEquals(1.1f, steppedSpeed(steppedSpeed(1f, quicker = true), quicker = true))
        assertEquals("1.15×", speedName(steppedSpeed(1.1f, quicker = true)))
    }

    @Test
    fun `steps stop at the slowest and the quickest`() {
        assertEquals(SPEEDS_FROM, steppedSpeed(SPEEDS_FROM, quicker = false))
        assertEquals(SPEEDS_TO, steppedSpeed(SPEEDS_TO, quicker = true))
    }

    @Test
    fun `the system's button goes on from a speed in between`() {
        assertEquals(Speed.Quicker, Speed.after(1.1f))
        assertEquals(Speed.Slower, Speed.after(3f))
    }
}
