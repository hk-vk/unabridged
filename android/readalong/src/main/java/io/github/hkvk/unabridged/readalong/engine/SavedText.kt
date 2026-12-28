package io.github.hkvk.unabridged.readalong.engine

import java.io.File
import java.io.FileOutputStream
import java.io.IOException
import java.io.RandomAccessFile
import kotlinx.serialization.SerializationException
import kotlinx.serialization.json.Json

/**
 * The pieces of one book, a line of JSON each. A new one goes at the end of the file, so whatever stops the app can
 * only ever cost the piece being written.
 */
internal class SavedText(private val file: File) {
    private val json = Json { ignoreUnknownKeys = true }

    fun read(): List<Piece> {
        if (!file.exists()) return emptyList()
        return file.readLines().mapNotNull { line ->
            try {
                json.decodeFromString<Piece>(line)
            } catch (_: SerializationException) {
                null // It was cut off.
            }
        }
    }

    @Throws(IOException::class)
    fun add(piece: Piece) {
        file.parentFile?.mkdirs()
        val before = if (wasCutOff()) "\n" else ""
        FileOutputStream(file, true).use { output ->
            output.write((before + json.encodeToString(piece) + "\n").encodeToByteArray())
            output.fd.sync()
        }
    }

    private fun wasCutOff(): Boolean = file.length() > 0 && RandomAccessFile(file, "r").use {
        it.seek(it.length() - 1)
        it.read() != '\n'.code
    }
}
