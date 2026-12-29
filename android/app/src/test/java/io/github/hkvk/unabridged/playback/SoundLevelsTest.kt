package io.github.hkvk.unabridged.playback

import androidx.media3.common.C
import androidx.media3.common.audio.AudioProcessor
import androidx.media3.common.audio.AudioProcessor.AudioFormat
import androidx.media3.common.audio.AudioProcessor.StreamMetadata
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import java.nio.ByteBuffer
import java.nio.ByteOrder

class SoundLevelsTest {
    private val levels = SoundLevels().apply {
        configure(AudioFormat(44_100, 2, C.ENCODING_PCM_16BIT))
        flush(StreamMetadata.DEFAULT)
    }

    @Test
    fun `passes sound on unchanged after the player sends nothing`() {
        levels.queueInput(AudioProcessor.EMPTY_BUFFER)
        assertFalse(levels.output.hasRemaining())

        val sound = ByteArray(8_000) { (it % 100).toByte() }
        levels.queueInput(ByteBuffer.wrap(sound).order(ByteOrder.nativeOrder()))
        val heard = levels.output
        assertArrayEquals(sound, ByteArray(heard.remaining()).also(heard::get))

        levels.queueInput(AudioProcessor.EMPTY_BUFFER)
        assertEquals(0, levels.output.remaining())
    }

    @Test
    fun `skips metering when inactive and measures loudness when active`() {
        val loud = ByteBuffer.allocate(8_820 * 4).order(ByteOrder.nativeOrder())
        while (loud.hasRemaining()) loud.putShort(12_000)
        loud.flip()

        levels.active = false
        levels.queueInput(loud.duplicate())
        assertEquals(0f, levels.at(50L), 0.0001f)

        levels.flush(StreamMetadata.DEFAULT)
        levels.active = true
        levels.queueInput(loud.duplicate())
        assertTrue("expected non-zero RMS when active", levels.at(50L) > 0.1f)
    }
}
