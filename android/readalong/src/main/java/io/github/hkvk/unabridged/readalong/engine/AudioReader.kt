package io.github.hkvk.unabridged.readalong.engine

import android.media.AudioFormat
import android.media.MediaCodec
import android.media.MediaFormat
import android.net.Uri
import androidx.media3.common.util.UnstableApi
import androidx.media3.datasource.DataSource
import androidx.media3.extractor.ExtractorsFactory
import androidx.media3.inspector.MediaExtractorCompat
import java.io.Closeable
import java.io.IOException
import java.io.InterruptedIOException
import java.nio.ByteBuffer
import java.nio.ByteOrder

/**
 * Reads pieces of an audio file as the 16 kHz mono samples a [Transcriber] takes. Its extractors should be the player's,
 * or the words drift away from the voice.
 */
@UnstableApi
class AudioReader(extractors: ExtractorsFactory, sources: DataSource.Factory, uri: Uri) : Closeable {
    private val sources = WatchedSources(sources)
    private val extractor = MediaExtractorCompat(extractors, this.sources)
    private val format: MediaFormat
    private val mime: String
    private var resampler: Resampler? = null
    private var resamplerRate = 0
    /** Reused across consecutive pieces to avoid allocating a ~6 MB decode buffer every 30 seconds. */
    private var decodeBuffer = FloatArray(0)

    init {
        try {
            extractor.setDataSource(uri, 0)
            val track = (0 until extractor.trackCount).firstOrNull { mimeOf(it).startsWith("audio/") }
                ?: throw IOException("No audio in this file")
            extractor.selectTrack(track)
            format = extractor.getTrackFormat(track)
            mime = mimeOf(track)
        } catch (error: Exception) {
            extractor.release()
            throw error
        }
    }

    /** The samples from [fromMs] up to [toMs], fewer when the file ends first. */
    @Throws(IOException::class)
    fun read(fromMs: Long, toMs: Long): FloatArray {
        if (toMs <= fromMs) return FloatArray(0)
        sources.failure = null
        extractor.seekTo(fromMs * 1000, MediaExtractorCompat.SEEK_TO_PREVIOUS_SYNC)
        val codec = try {
            MediaCodec.createDecoderByType(mime)
        } catch (error: IllegalArgumentException) {
            throw IOException("This phone has no decoder for $mime", error)
        }
        try {
            codec.configure(format, null, null, 0)
            codec.start()
            val samples = decode(codec, fromMs * 1000, toMs * 1000)
            sources.failure?.let { throw it }
            return samples
        } catch (error: IllegalStateException) {
            throw IOException("This audio can't be decoded", error)
        } finally {
            codec.release()
        }
    }

    /** Releases the scratch decode buffer while keeping the extractor and its seek table open. */
    fun freeBuffer() {
        decodeBuffer = FloatArray(0)
    }

    override fun close() {
        freeBuffer()
        extractor.release()
    }

    private fun mimeOf(track: Int) = extractor.getTrackFormat(track).getString(MediaFormat.KEY_MIME).orEmpty()

    private fun decode(codec: MediaCodec, fromUs: Long, toUs: Long): FloatArray {
        val info = MediaCodec.BufferInfo()
        // Known once the first buffer is out: the file's own header can be wrong about both for HE-AAC.
        var rate = 0
        var channels = 0
        var mono = FloatArray(0)
        var size = 0
        var wanted = Int.MAX_VALUE
        var fed = false
        while (size < wanted) {
            if (Thread.interrupted()) throw InterruptedIOException("Cancelled")
            if (!fed) fed = feed(codec, toUs)
            val index = codec.dequeueOutputBuffer(info, WAIT_US)
            if (index < 0) continue
            if (rate == 0) {
                rate = codec.outputFormat.getInteger(MediaFormat.KEY_SAMPLE_RATE)
                channels = codec.outputFormat.getInteger(MediaFormat.KEY_CHANNEL_COUNT)
                if (!hasShortSamples(codec.outputFormat)) throw IOException("These samples aren't 16-bit")
                wanted = ((toUs - fromUs) * rate / 1_000_000).toInt()
                mono = if (decodeBuffer.size >= wanted) decodeBuffer else FloatArray(wanted).also { decodeBuffer = it }
            }
            val frames = info.size / 2 / channels
            val early = ((fromUs - info.presentationTimeUs) * rate / 1_000_000).coerceIn(0, frames.toLong()).toInt()
            val taken = minOf(frames - early, wanted - size)
            if (taken > 0) {
                mix(codec.getOutputBuffer(index)!!, info.offset, early, taken, channels, mono, size)
                size += taken
            }
            codec.releaseOutputBuffer(index, false)
            if (info.flags and MediaCodec.BUFFER_FLAG_END_OF_STREAM != 0) break
        }
        if (rate == 0) return FloatArray(0)
        // Return a fresh copy only when rate == SPEECH_RATE (so the caller never aliases decodeBuffer).
        if (rate == SPEECH_RATE) return mono.copyOf(size)
        val cached = resampler?.takeIf { resamplerRate == rate } ?: Resampler(rate).also {
            resampler = it
            resamplerRate = rate
        }
        return cached.resample(mono, size)
    }

    /** Hands the decoder its next packet. True once it has had the last one. */
    private fun feed(codec: MediaCodec, toUs: Long): Boolean {
        val index = codec.dequeueInputBuffer(WAIT_US)
        if (index < 0) return false
        val size = extractor.readSampleData(codec.getInputBuffer(index)!!, 0)
        val last = size < 0 || extractor.sampleTime >= toUs + MARGIN_US
        if (last) {
            codec.queueInputBuffer(index, 0, 0, 0, MediaCodec.BUFFER_FLAG_END_OF_STREAM)
        } else {
            codec.queueInputBuffer(index, 0, size, extractor.sampleTime, 0)
            extractor.advance()
        }
        return last
    }

    private fun hasShortSamples(output: MediaFormat) = !output.containsKey(MediaFormat.KEY_PCM_ENCODING) ||
        output.getInteger(MediaFormat.KEY_PCM_ENCODING) == AudioFormat.ENCODING_PCM_16BIT

    private fun mix(
        buffer: ByteBuffer, offset: Int, skipped: Int, frames: Int, channels: Int, into: FloatArray, at: Int,
    ) {
        val samples = buffer.order(ByteOrder.nativeOrder()).position(offset).let { buffer.asShortBuffer() }
        for (frame in 0 until frames) {
            var sum = 0
            for (channel in 0 until channels) sum += samples.get((skipped + frame) * channels + channel)
            into[at + frame] = sum / (channels * 32768f)
        }
    }

    private companion object {
        const val WAIT_US = 10_000L

        /** Decoders hold a little back, so they are given slightly more than is wanted. */
        const val MARGIN_US = 200_000L
    }
}
