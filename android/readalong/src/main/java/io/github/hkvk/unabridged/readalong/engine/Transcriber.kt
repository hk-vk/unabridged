package io.github.hkvk.unabridged.readalong.engine

import java.io.Closeable
import java.io.File
import java.io.IOException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.awaitCancellation
import kotlinx.coroutines.cancel
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.launch

/** Something heard, with its place in the audio it was heard in. */
data class Spoken(val text: String, val startMs: Long, val endMs: Long)

/** [words] is empty when the model only gives times for whole lines. */
data class Transcript(val lines: List<Spoken>, val words: List<Spoken>)

/** A speech model held in memory. Use it from one thread at a time, and close it to free the memory. */
class Transcriber private constructor(private var handle: Long) : Closeable {
    /** Transcribes the first [count] 16 kHz mono [samples] on this thread. Cancelling stops the model too. */
    @Throws(IOException::class)
    suspend fun transcribe(samples: FloatArray, language: SpokenLanguage, count: Int = samples.size): Transcript = coroutineScope {
        val watch = launch(Dispatchers.Default) {
            try {
                awaitCancellation()
            } finally {
                stop(handle)
            }
        }
        try {
            read(samples, count, language.code)
        } finally {
            watch.cancel()
        }
    }

    private fun read(samples: FloatArray, count: Int, language: String): Transcript {
        check(handle != 0L) { "Closed" }
        val rows = run(handle, samples, count, language).decodeToString().lines().filter(String::isNotEmpty).map { it.split('\t') }
        fun spoken(kind: String) = rows.filter { it[0] == kind }.map { Spoken(it[3].trim(), it[1].toLong(), it[2].toLong()) }
        return Transcript(lines = spoken("l"), words = spoken("w"))
    }

    override fun close() {
        if (handle != 0L) free(handle)
        handle = 0
    }

    companion object {
        @Throws(IOException::class)
        fun open(model: File, threads: Int, kernels: Kernels = Kernels.best()): Transcriber {
            System.loadLibrary(kernels.library)
            return Transcriber(load(model.path, threads))
        }

        @JvmStatic private external fun load(file: String, threads: Int): Long
        @JvmStatic private external fun run(handle: Long, samples: FloatArray, count: Int, language: String): ByteArray
        @JvmStatic private external fun stop(handle: Long)
        @JvmStatic private external fun free(handle: Long)
    }
}
