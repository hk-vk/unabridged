package io.github.hkvk.unabridged.readalong.engine

import android.net.Uri

/** A book to transcribe: its files in order, and the language it is read in. */
data class Narration(val id: String, val language: SpokenLanguage, val parts: List<Part>) {
    /** [uri] is anything the extractors given to [ReadAlongEngine] can open. */
    data class Part(val uri: Uri, val lengthMs: Long)

    val lengthMs: Long get() = parts.sumOf { it.lengthMs }
}
