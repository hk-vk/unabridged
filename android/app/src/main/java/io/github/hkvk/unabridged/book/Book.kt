package io.github.hkvk.unabridged.book

import kotlinx.serialization.Serializable

/** A book in the library, wherever its audio lives. */
@Serializable
data class Book(
    val id: String,
    val title: String,
    val author: String,
    val narrator: String,
    val parts: List<AudioPart>,
    val chapters: List<Chapter>,
    /** The cover's characteristic colour, which every book colour derives from. */
    val coverColor: Int,
    val addedAt: Long,
) {
    val durationMs: Long get() = parts.sumOf { it.lengthMs }
}

/** One audio file. Several in a row make up a book split across files. */
@Serializable
data class AudioPart(val uri: String, val lengthMs: Long)

/** Chapters cover the whole book without gaps, whatever files they fall in. */
@Serializable
data class Chapter(val title: String, val startMs: Long, val lengthMs: Long) {
    val endMs: Long get() = startMs + lengthMs
}
