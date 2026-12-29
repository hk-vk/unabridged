package io.github.hkvk.unabridged.ui.player

import io.github.hkvk.unabridged.playback.Sleep
import io.github.hkvk.unabridged.ui.shouldKeepScreenAwake
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class ReadAlongAwakeTest {
    @Test
    fun `keeps screen awake only when Read Along is visible and playing with sleep timer off`() {
        assertTrue(shouldKeepScreenAwake(READING, searching = false, covered = false, playing = true, sleep = Sleep.Off))

        assertFalse(shouldKeepScreenAwake(READING, searching = true, covered = false, playing = true, sleep = Sleep.Off))
        assertFalse(shouldKeepScreenAwake(READING, searching = false, covered = true, playing = true, sleep = Sleep.Off))
        assertFalse(shouldKeepScreenAwake(READING, searching = false, covered = false, playing = false, sleep = Sleep.Off))
        assertFalse(shouldKeepScreenAwake(READING, searching = false, covered = false, playing = true, sleep = Sleep.EndOfChapter()))
        assertFalse(shouldKeepScreenAwake(READING, searching = false, covered = false, playing = true, sleep = Sleep.Countdown(60_000L, 0L)))
        assertFalse(shouldKeepScreenAwake(PLAYER, searching = false, covered = false, playing = true, sleep = Sleep.Off))
        assertFalse(shouldKeepScreenAwake(DOCKED, searching = false, covered = false, playing = true, sleep = Sleep.Off))
    }
}
