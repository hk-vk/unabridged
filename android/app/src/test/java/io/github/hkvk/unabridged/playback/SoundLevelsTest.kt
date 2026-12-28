package io.github.hkvk.unabridged.playback

import androidx.media3.common.C
import androidx.media3.common.audio.AudioProcessor
import androidx.media3.common.audio.AudioProcessor.AudioFormat
import androidx.media3.common.audio.AudioProcessor.StreamMetadata
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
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
}
