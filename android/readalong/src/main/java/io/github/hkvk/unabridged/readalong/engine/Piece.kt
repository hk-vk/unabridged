package io.github.hkvk.unabridged.readalong.engine

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable

/** A stretch of the book that was transcribed. Times are from the start of the book. */
@Serializable
internal data class Piece(
    @SerialName("from") val fromMs: Long,
    @SerialName("to") val toMs: Long,
    val words: List<HeardWord>,
    /** Whether the model gave each word its own moment, or only the line. Null in text from before this was saved. */
    @SerialName("timed") val timesWords: Boolean? = null,
) {
    /** Broken up when shown rather than when saved, so better breaks need no new transcription. */
    val lines: List<TimedLine> by lazy {
        val lines = breakLines(words)
        if (timesWords == false) lines.map { it.copy(timesWords = false) } else lines
    }
}

@Serializable
internal data class HeardWord(
    @SerialName("t") val text: String,
    @SerialName("s") val startMs: Long,
    @SerialName("e") val endMs: Long,
)

/** What a model heard in audio that starts at [atMs], word by word. */
internal fun Transcript.wordsAt(atMs: Long): List<HeardWord> {
    val spoken = words.ifEmpty { lines.flatMap(::shareOut) }
    var earliest = 0L
    return spoken.filter { it.text.isNotBlank() }.map { word ->
        // Never before the word ahead of it, so lines stay in order.
        val start = maxOf(word.startMs, earliest)
        earliest = start
        HeardWord(word.text.trim(), atMs + start, atMs + maxOf(word.endMs, start))
    }
}

/** Shares a line's time out over its words by length, with a breath after punctuation. */
private fun shareOut(line: Spoken): List<Spoken> {
    val words = line.text.split(' ').filter(String::isNotEmpty)
    if (words.isEmpty()) return emptyList()
    val breaths = words.mapIndexed { index, word ->
        when {
            index == words.lastIndex -> 0
            ending(word) in ".!?…" -> 6
            ending(word) in ",;:—–" -> 3
            else -> 0
        }
    }
    val scale = (line.endMs - line.startMs).toDouble() / (words.sumOf { it.length + 1 } + breaths.sum())
    var at = line.startMs.toDouble()
    return words.mapIndexed { index, word ->
        val start = at
        val end = start + (word.length + 1) * scale
        at = end + breaths[index] * scale
        Spoken(word, start.toLong(), end.toLong())
    }
}
