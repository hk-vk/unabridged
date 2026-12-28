package io.github.hkvk.unabridged.sleepalert

import io.github.hkvk.unabridged.MINUTE
import io.github.hkvk.unabridged.playback.Sleep
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class SleepAlertContentTest {
    private fun content(sleep: Sleep, playing: Boolean, clock: Long = 0) =
        sleepAlertContent(sleep, 15 * MINUTE, 60 * MINUTE, playing, clock) { "at ${it / MINUTE}" }

    private val countdown = Sleep.Countdown(15 * MINUTE, 0)

    @Test
    fun `counts down to the moment it pauses`() {
        val content = content(countdown, playing = true)
        assertEquals("Pauses at at 15", content?.text)
        assertEquals(15 * MINUTE, content?.endsAt)
    }

    @Test
    fun `a little drift doesn't change it`() =
        assertEquals(content(countdown, playing = true), content(countdown, playing = true, clock = 400))

    @Test
    fun `a paused book counts nothing down`() {
        val content = content(countdown, playing = false)
        assertNull(content?.endsAt)
        assertEquals("15 min", content?.chip)
    }

    @Test
    fun `the bar shows how much has passed, playing or not`() {
        assertEquals(75, content(countdown, playing = true)?.passed)
        assertEquals(75, content(countdown, playing = false)?.passed)
    }

    @Test
    fun `a playing book counts down to the end of its chapter`() {
        val content = playingAlertContent("Snowline", 8 * MINUTE, 32 * MINUTE, clock = 0)
        assertEquals("Snowline", content.title)
        assertEquals(8 * MINUTE, content.endsAt)
        assertEquals(75, content.passed)
    }

    @Test
    fun `no timer, no alert`() = assertNull(content(Sleep.Off, playing = true))
}
