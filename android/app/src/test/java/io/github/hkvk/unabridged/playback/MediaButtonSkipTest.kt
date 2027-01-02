package io.github.hkvk.unabridged.playback

import androidx.media3.common.Player
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class MediaButtonSkipTest {
    @Test
    fun `next and previous on headphones skip 30 seconds instead of a chapter`() {
        assertEquals(30_000L, skipOf(Player.COMMAND_SEEK_TO_NEXT))
        assertEquals(30_000L, skipOf(Player.COMMAND_SEEK_TO_NEXT_MEDIA_ITEM))
        assertEquals(-30_000L, skipOf(Player.COMMAND_SEEK_TO_PREVIOUS))
        assertEquals(-30_000L, skipOf(Player.COMMAND_SEEK_TO_PREVIOUS_MEDIA_ITEM))
    }

    @Test
    fun `dragging the system's bar still goes to that place`() {
        assertNull(skipOf(Player.COMMAND_SEEK_IN_CURRENT_MEDIA_ITEM))
        assertNull(skipOf(Player.COMMAND_SEEK_TO_MEDIA_ITEM))
    }
}
