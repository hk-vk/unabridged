package io.github.hkvk.unabridged.readalong.engine

import java.io.Closeable
import java.io.File
import java.io.IOException
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.awaitCancellation
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.launch

/** Something heard, with its place in the audio it was heard in. */
data class Spoken(val text: String, val startMs: Long, val endMs: Long)

/** [words] is empty when the model only gives times for whole lines. */
data class Transcript(val lines: List<Spoken>, val words: List<Spoken>)

/** A speech model held in memory. Use it from one thread at a time, and close it to free the memory. */
abstract class Transcriber internal constructor(@Volatile private var handle: Long) : Closeable {
    /** Transcribes the first [count] 16 kHz mono [samples] on this thread. Cancelling stops the model too. */
    @Throws(IOException::class)
    suspend fun transcribe(
        samples: FloatArray,
        language: SpokenLanguage,
        count: Int = samples.size,
        vocabulary: List<String> = emptyList(),
    ): Transcript = coroutineScope {
        currentCoroutineContext().ensureActive()
        val native = handle
        check(native != 0L) { "Closed" }
        stopped(native, false)
        val watch = launch(Dispatchers.Default, start = CoroutineStart.UNDISPATCHED) {
            try {
                awaitCancellation()
            } finally {
                stopped(native, true)
            }
        }
        try {
            currentCoroutineContext().ensureActive()
            read(native, samples, count, language.code, vocabulary.toTypedArray())
        } finally {
            watch.cancel()
        }
    }

    private fun read(native: Long, samples: FloatArray, count: Int, language: String, vocabulary: Array<String>): Transcript {
        val rows = rows(native, samples, count, language, vocabulary).decodeToString().lines().filter(String::isNotEmpty).map { it.split('\t') }
        fun spoken(kind: String) = rows.filter { it[0] == kind }.map { Spoken(it[3].trim(), it[1].toLong(), it[2].toLong()) }
        return Transcript(lines = spoken("l"), words = spoken("w"))
    }

    override fun close() {
        val native = handle
        handle = 0L
        if (native != 0L) release(native)
    }

    /** A line for each thing heard: its kind, start and end in ms, and text, split by tabs. */
    protected abstract fun rows(handle: Long, samples: FloatArray, count: Int, language: String, vocabulary: Array<String>): ByteArray

    /** From any thread. The run ends as soon as the model next looks. */
    protected abstract fun stopped(handle: Long, stopped: Boolean)

    protected abstract fun release(handle: Long)

    companion object {
        /** Opens the [file] of a [model]. */
        @Throws(IOException::class)
        fun open(model: SpeechModel, file: File, threads: Int): Transcriber =
            if (model.isPack) PackTranscriber.open(file, threads) else ModelTranscriber.open(file, threads)
    }
}

/** Parakeet and Whisper, through transcribe.cpp. */
class ModelTranscriber private constructor(handle: Long) : Transcriber(handle) {
    override fun rows(handle: Long, samples: FloatArray, count: Int, language: String, vocabulary: Array<String>) =
        run(handle, samples, count, language, vocabulary)

    override fun stopped(handle: Long, stopped: Boolean) = if (stopped) stop(handle) else clearStop(handle)

    override fun release(handle: Long) = free(handle)

    companion object {
        @Throws(IOException::class)
        fun open(model: File, threads: Int, kernels: Kernels = Kernels.best()): Transcriber {
            System.loadLibrary(kernels.library)
            return ModelTranscriber(load(model.path, threads))
        }

        @JvmStatic private external fun load(file: String, threads: Int): Long
        @JvmStatic private external fun run(handle: Long, samples: FloatArray, count: Int, language: String, vocabulary: Array<String>): ByteArray
        @JvmStatic private external fun clearStop(handle: Long)
        @JvmStatic private external fun stop(handle: Long)
        @JvmStatic private external fun free(handle: Long)
    }
}

/** Language packs, through the Rust library desktop uses too (`crates/speech`). It picks the processor's best by itself. */
class PackTranscriber private constructor(handle: Long) : Transcriber(handle) {
    override fun rows(handle: Long, samples: FloatArray, count: Int, language: String, vocabulary: Array<String>) =
        run(handle, samples, count, language, vocabulary)

    override fun stopped(handle: Long, stopped: Boolean) = setStopped(handle, stopped)

    override fun release(handle: Long) = free(handle)

    companion object {
        @Throws(IOException::class)
        fun open(pack: File, threads: Int): Transcriber {
            System.loadLibrary("speech")
            return PackTranscriber(load(pack.path, threads))
        }

        @JvmStatic private external fun load(file: String, threads: Int): Long
        @JvmStatic private external fun run(handle: Long, samples: FloatArray, count: Int, language: String, vocabulary: Array<String>): ByteArray
        @JvmStatic private external fun setStopped(handle: Long, stopped: Boolean)
        @JvmStatic private external fun free(handle: Long)
    }
}
