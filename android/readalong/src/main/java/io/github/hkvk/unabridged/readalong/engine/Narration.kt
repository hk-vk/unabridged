package io.github.hkvk.unabridged.readalong.engine

import android.net.Uri

/**
 * A book to transcribe: its files in order, and the language it is read in. [streamed] when it is still fetched as it is
 * read. Its [id] and length are the same once it is on the phone, and so is its text.
 */
data class Narration(
    val id: String,
    val language: SpokenLanguage,
    val parts: List<Part>,
    val chapterStarts: List<Long> = emptyList(),
    val streamed: Boolean = false,
    val vocabulary: List<String> = emptyList(),
    val transcribeWholeBook: Boolean = false,
) {
    /** [uri] is anything the sources given to [ReadAlongEngine] can open. */
    data class Part(val uri: Uri, val lengthMs: Long)

    val lengthMs: Long get() = parts.sumOf { it.lengthMs }
}
