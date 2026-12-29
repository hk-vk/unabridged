package io.github.hkvk.unabridged.playback

import org.junit.Assert.assertEquals
import org.junit.Test

class NextLookDelayTest {
    @Test
    fun `sleeps until next save when chapter and sleep timer are far away`() {
        val delay = nextLookDelayMs(
            chapterRemainingMs = 600_000L,
            speed = 1f,
            sleepLeftMs = null,
            sinceSaveMs = 0L,
            sinceStatsFlushMs = 0L,
        )
        assertEquals(30_000L, delay)
    }

    @Test
    fun `wakes on chapter boundary adjusted for playback speed`() {
        val delay = nextLookDelayMs(
            chapterRemainingMs = 4_000L,
            speed = 2f,
            sleepLeftMs = null,
            sinceSaveMs = 0L,
            sinceStatsFlushMs = 0L,
        )
        assertEquals(2_001L, delay)
    }

    @Test
    fun `wakes on sleep timer when sooner than save interval`() {
        val delay = nextLookDelayMs(
            chapterRemainingMs = 600_000L,
            speed = 1f,
            sleepLeftMs = 1_500L,
            sinceSaveMs = 0L,
            sinceStatsFlushMs = 0L,
        )
        assertEquals(1_500L, delay)
    }

    @Test
    fun `does not spin on the final chapter when no next chapter exists`() {
        val delay = nextLookDelayMs(
            chapterRemainingMs = null,
            speed = 1f,
            sleepLeftMs = null,
            sinceSaveMs = 0L,
            sinceStatsFlushMs = 0L,
        )
        assertEquals(30_000L, delay)
    }

    @Test
    fun `clamps very small remaining delays to avoid tight spins`() {
        val delay = nextLookDelayMs(
            chapterRemainingMs = 10L,
            speed = 2f,
            sleepLeftMs = null,
            sinceSaveMs = 0L,
            sinceStatsFlushMs = 0L,
        )
        assertEquals(50L, delay)
    }
}
