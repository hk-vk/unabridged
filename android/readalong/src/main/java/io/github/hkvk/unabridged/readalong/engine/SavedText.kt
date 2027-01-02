package io.github.hkvk.unabridged.readalong.engine

import java.io.File
import java.io.FileOutputStream
import java.io.IOException
import java.io.RandomAccessFile
import java.nio.file.AtomicMoveNotSupportedException
import java.nio.file.Files
import java.nio.file.StandardCopyOption
import kotlin.math.abs
import kotlinx.serialization.SerializationException
import kotlinx.serialization.json.Json

/**
 * The pieces of one book, a line of JSON each. A new one goes at the end of the file, so whatever stops the app can
 * only ever cost the piece being written.
 */
internal class SavedText(private val file: File) {
    /** Whisper started this file, so text that doesn't say has no moment for each word. */
    private val linesOnly = "-${SpeechModel.OtherLanguages.id}-" in file.name

    fun read(): List<Piece> {
        if (!file.exists()) return emptyList()
        return file.useLines { lines ->
            lines.mapNotNull { line ->
                try {
                    json.decodeFromString<Piece>(line)
                } catch (_: SerializationException) {
                    null // It was cut off.
                }
            }.toList()
        }
    }

    /** Reads directly into broken, chronologically sorted [TimedPiece]s so raw word lists can be GC'd line by line. */
    fun readBroken(): List<TimedPiece> {
        if (!file.exists()) return emptyList()
        return file.useLines { lines ->
            lines.mapNotNull { line ->
                try {
                    val saved = json.decodeFromString<Piece>(line)
                    val piece = if (saved.timesWords == null && linesOnly) saved.copy(timesWords = false) else saved
                    TimedPiece(piece.fromMs, piece.toMs, piece.lines)
                } catch (_: SerializationException) {
                    null // It was cut off.
                }
            }.sortedBy { it.fromMs }.toList()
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

    /**
     * Atomically removes saved pieces overlapping `[fromMs, toMs)` while preserving
     * every other stretch of the book (for single-chapter re-transcription), streaming
     * line-by-line so long books never load all pieces into heap at once.
     */
    fun clearRange(fromMs: Long, toMs: Long) {
        if (!file.exists() || toMs <= fromMs) return
        val tmp = File(file.parentFile, "${file.name}.tmp")
        var keptAny = false
        try {
            FileOutputStream(tmp).use { output ->
                file.useLines { lines ->
                    for (line in lines) {
                        val piece = try {
                            json.decodeFromString<Piece>(line)
                        } catch (_: SerializationException) {
                            continue
                        }
                        if (piece.toMs <= fromMs || piece.fromMs >= toMs) {
                            output.write((line + "\n").encodeToByteArray())
                            keptAny = true
                        }
                    }
                }
                output.fd.sync()
            }
            if (!keptAny) {
                tmp.delete()
                file.delete()
                return
            }
            try {
                Files.move(tmp.toPath(), file.toPath(), StandardCopyOption.ATOMIC_MOVE, StandardCopyOption.REPLACE_EXISTING)
            } catch (_: AtomicMoveNotSupportedException) {
                Files.move(tmp.toPath(), file.toPath(), StandardCopyOption.REPLACE_EXISTING)
            }
        } catch (_: IOException) {
            tmp.delete()
        }
    }

    companion object {
        private val json = Json { ignoreUnknownKeys = true }

        /** Lengths this close are the same recording: a stream and a download of it can differ a little. */
        private const val SAME_LENGTH_MS = 2_000L

        /** The text in [folder] of the recording that [kind] was made from, or where to keep it. */
        fun of(folder: File, kind: String, lengthMs: Long): SavedText = of(folder, listOf(kind), lengthMs)

        /** The same for the first of [kinds] there is text of. New text is of the first kind. */
        fun of(folder: File, kinds: List<String>, lengthMs: Long): SavedText {
            val files = folder.listFiles().orEmpty()
            val before = kinds.firstNotNullOfOrNull { kind ->
                files.find { file ->
                    val length = file.name.removeSurrounding("$kind-", ".jsonl").toLongOrNull()
                    length != null && abs(length - lengthMs) <= SAME_LENGTH_MS
                }
            }
            return SavedText(before ?: File(folder, "${kinds.first()}-$lengthMs.jsonl"))
        }
    }

    private fun wasCutOff(): Boolean = file.length() > 0 && RandomAccessFile(file, "r").use {
        it.seek(it.length() - 1)
        it.read() != '\n'.code
    }
}
