package io.github.hkvk.unabridged.playback

import io.github.hkvk.unabridged.MINUTE
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Test

class SleepTimerTest {
    private var now = 0L
    private val timer = SleepTimer { now }

    @Test
    fun `time passes only while playing`() {
        timer.startMinutes(15)
        now += 5 * MINUTE
        assertEquals(15 * MINUTE, timer.leftMs())
        timer.setPlaying(true)
        now += 5 * MINUTE
        assertEquals(10 * MINUTE, timer.leftMs())
        timer.setPlaying(false)
        now += 5 * MINUTE
        assertEquals(10 * MINUTE, timer.leftMs())
    }

    @Test
    fun `added time goes on top of what is left`() {
        timer.setPlaying(true)
        timer.startMinutes(15)
        now += 5 * MINUTE
        timer.addMinutes(15)
        assertEquals(25 * MINUTE, timer.leftMs())
    }

    @Test
    fun `one button goes through the lengths and then off`() {
        timer.setPlaying(true)
        val lengths = List(5) {
            timer.step()
            now += 2_000
            timer.leftMs()?.let { left -> (left + 2_000) / MINUTE }
        }
        assertEquals(listOf(15L, 30L, 45L, 60L, null), lengths)
    }

    @Test
    fun `several chapters are counted down to the last`() {
        assertFalse(timer.chapterEnded())
        timer.startEndOfChapter(3)
        assertEquals(listOf(false, false, true), List(3) { timer.chapterEnded() })
        assertEquals(Sleep.EndOfChapter(left = 1, of = 3), timer.state.value)
    }

    @Test
    fun `the button turns off a timer for the end of the chapter`() {
        timer.startEndOfChapter()
        timer.step()
        assertEquals(Sleep.Off, timer.state.value)
        assertNull(timer.leftMs())
    }
}
