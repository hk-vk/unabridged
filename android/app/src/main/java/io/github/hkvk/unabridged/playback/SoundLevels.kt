package io.github.hkvk.unabridged.playback

import androidx.media3.common.C
import androidx.media3.common.audio.AudioProcessor.AudioFormat
import androidx.media3.common.audio.AudioProcessor.StreamMetadata
import androidx.media3.common.audio.AudioProcessor.UnhandledAudioFormatException
import androidx.media3.common.audio.BaseAudioProcessor
import java.nio.ByteBuffer
import kotlin.math.log10
import kotlin.math.sqrt

private const val WINDOW_MS = 20
private const val KEPT = 256

/**
 * Measures how loud the audio is on its way to the speaker, so the sound bars
 * need no microphone. Audio passes here well before it is heard, so each level
 * is kept with its place in the file and looked up when that place plays.
 */
class SoundLevels(
    /** Disabled when no sound bars are visible (full player, read along, or screen off) to avoid per-sample RMS work. */
    @Volatile var active: Boolean = false,
) : BaseAudioProcessor() {
    private val times = LongArray(KEPT) { -1 }
    private val levels = FloatArray(KEPT)

    private var startMs = 0L
    private var framesSeen = 0L
    private var sum = 0.0
    private var samples = 0

    /** The loudness at [positionMs] in the current file, from 0 to 1. */
    fun at(positionMs: Long): Float {
        if (positionMs < 0) return 0f
        val window = positionMs / WINDOW_MS
        val slot = (window % KEPT).toInt()
        return if (times[slot] == window) levels[slot] else 0f
    }

    override fun onConfigure(inputAudioFormat: AudioFormat): AudioFormat {
        if (inputAudioFormat.encoding != C.ENCODING_PCM_16BIT) throw UnhandledAudioFormatException(inputAudioFormat)
        return inputAudioFormat
    }

    override fun onFlush(streamMetadata: StreamMetadata) {
        startMs = streamMetadata.positionOffsetUs / 1000
        framesSeen = 0
        sum = 0.0
        samples = 0
    }

    override fun queueInput(inputBuffer: ByteBuffer) {
        // The player often sends nothing, in a shared buffer that can't be copied onto itself.
        if (!inputBuffer.hasRemaining()) return
        if (active) measure(inputBuffer.duplicate().order(inputBuffer.order()))
        replaceOutputBuffer(inputBuffer.remaining()).put(inputBuffer).flip()
    }

    private fun measure(audio: ByteBuffer) {
        val channels = inputAudioFormat.channelCount
        val windowFrames = inputAudioFormat.sampleRate * WINDOW_MS / 1000
        while (audio.remaining() >= 2 * channels) {
            // One channel is enough to see speech.
            val sample = audio.getShort() / 32768.0
            audio.position(audio.position() + 2 * (channels - 1))
            sum += sample * sample
            samples++
            framesSeen++
            if (samples == windowFrames) keep()
        }
    }

    private fun keep() {
        val window = (startMs + framesSeen * 1000 / inputAudioFormat.sampleRate - 1).coerceAtLeast(0) / WINDOW_MS
        val slot = (window % KEPT).toInt()
        levels[slot] = loudness(sqrt(sum / samples))
        times[slot] = window
        sum = 0.0
        samples = 0
    }
}

/** Places a signal's strength between a quiet room, 0, and a raised voice, 1. */
fun loudness(rms: Double): Float {
    if (rms <= 0) return 0f
    val decibels = 20 * log10(rms)
    return ((decibels + 46) / 34).toFloat().coerceIn(0f, 1f)
}
