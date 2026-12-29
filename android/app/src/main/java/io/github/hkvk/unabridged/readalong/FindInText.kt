package io.github.hkvk.unabridged.readalong

import io.github.hkvk.unabridged.book.Chapter
import io.github.hkvk.unabridged.readalong.engine.TimedText

/** A sentence with the words searched for: where they are in [text], and when they are spoken. */
data class Found(val text: String, val at: IntRange, val startMs: Long)

/** How much of a long sentence to keep in front of what was found. */
private const val LEAD_IN_LETTERS = 40

/** The chapters with [wanted] in their names, and where in them it is. */
fun List<Chapter>.find(wanted: String): List<Found> = if (wanted.isBlank()) emptyList() else mapNotNull { chapter ->
    val at = chapter.title.indexOf(wanted.trim(), ignoreCase = true)
    if (at < 0) null else Found(chapter.title, at until at + wanted.trim().length, chapter.startMs)
}

/** The sentences with [wanted] in them, in the book's order. */
fun TimedText.find(wanted: String): List<Found> {
    if (wanted.isBlank()) return emptyList()
    return bySentence().lines.mapNotNull { sentence ->
        val text = sentence.text
        val at = text.indexOf(wanted.trim(), ignoreCase = true)
        if (at < 0) return@mapNotNull null
        // A word longer than that is kept whole.
        val cut = if (at <= LEAD_IN_LETTERS) 0 else (text.indexOf(' ', at - LEAD_IN_LETTERS) + 1).takeIf { it in 1..at } ?: (text.lastIndexOf(' ', at) + 1)
        val before = if (cut == 0) "" else "…"
        val from = at - cut + before.length
        val word = text.substring(0, at).count { it == ' ' }
        Found(before + text.substring(cut), from until from + wanted.trim().length, sentence.words[word.coerceAtMost(sentence.words.lastIndex)].startMs)
    }
}
