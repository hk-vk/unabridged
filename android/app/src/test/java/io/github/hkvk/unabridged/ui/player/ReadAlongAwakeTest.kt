package io.github.hkvk.unabridged.ui.player

import io.github.hkvk.unabridged.ui.shouldKeepScreenAwake
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class ReadAlongAwakeTest {
    @Test
    fun `keeps screen awake while Read Along is visible and playing`() {
        assertTrue(shouldKeepScreenAwake(READING, searching = false, covered = false, playing = true))

        assertFalse(shouldKeepScreenAwake(READING, searching = true, covered = false, playing = true))
        assertFalse(shouldKeepScreenAwake(READING, searching = false, covered = true, playing = true))
        assertFalse(shouldKeepScreenAwake(READING, searching = false, covered = false, playing = false))
        assertFalse(shouldKeepScreenAwake(PLAYER, searching = false, covered = false, playing = true))
        assertFalse(shouldKeepScreenAwake(DOCKED, searching = false, covered = false, playing = true))
    }
}
