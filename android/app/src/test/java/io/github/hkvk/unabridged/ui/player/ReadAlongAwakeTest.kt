package io.github.hkvk.unabridged.ui.player

import io.github.hkvk.unabridged.playback.Sleep
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class ReadAlongAwakeTest {
    @Test
    fun `keeps screen awake only when reading live text while playing with sleep timer off`() {
        assertTrue(shouldKeepScreenAwake(READING, sideBySide = false, hasText = true, playing = true, sleep = Sleep.Off))
        assertTrue(shouldKeepScreenAwake(PLAYER, sideBySide = true, hasText = true, playing = true, sleep = Sleep.Off))

        assertFalse(shouldKeepScreenAwake(READING, sideBySide = false, hasText = true, playing = false, sleep = Sleep.Off))
        assertFalse(shouldKeepScreenAwake(READING, sideBySide = false, hasText = true, playing = true, sleep = Sleep.EndOfChapter()))
        assertFalse(shouldKeepScreenAwake(READING, sideBySide = false, hasText = true, playing = true, sleep = Sleep.Countdown(60_000L, 0L)))
        assertFalse(shouldKeepScreenAwake(PLAYER, sideBySide = false, hasText = true, playing = true, sleep = Sleep.Off))
        assertFalse(shouldKeepScreenAwake(DOCKED, sideBySide = true, hasText = true, playing = true, sleep = Sleep.Off))
        assertFalse(shouldKeepScreenAwake(READING, sideBySide = false, hasText = false, playing = true, sleep = Sleep.Off))
    }
}
