package io.github.hkvk.unabridged.readalong.engine

import kotlin.math.abs

/** A line longer than this many characters is broken again. */
private const val LONGEST = 60

/** No break leaves fewer characters than this on either side. */
private const val SHORTEST = 14

/** A silence this long is a natural place to break. */
private const val PAUSE_MS = 250

internal const val SENTENCE_ENDS = ".!?…"

/** Words that open a clause. */
private val OPENERS = setOf(
    "and", "as", "because", "before", "but", "for", "if", "in", "into", "like", "or", "so",
    "than", "that", "to", "when", "where", "which", "while", "who", "with",
)

/** Words that shouldn't be left hanging at the end of a line. */
private val HANGING = setOf(
    "a", "an", "and", "are", "at", "be", "been", "but", "by", "can", "could", "for", "from",
    "had", "has", "have", "her", "his", "i", "in", "is", "its", "my", "of", "on", "or", "our",
    "should", "that", "the", "their", "these", "they", "this", "to", "very", "was", "we",
    "were", "will", "with", "would", "you", "your",
)

/** Breaks words into sentences, and those into the short lines read along shows, by the desktop app's rules. */
internal fun breakLines(words: List<HeardWord>): List<TimedLine> {
    val lines = mutableListOf<TimedLine>()
    var start = 0
    for (index in words.indices) {
        val sentence = words.subList(start, index + 1)
        if (index == words.lastIndex || ending(words[index].text) in SENTENCE_ENDS && !isTitle(words[index].text) && lengthOf(sentence) >= SHORTEST) {
            breakUp(sentence, lines)
            start = index + 1
        }
    }
    return lines
}

private fun breakUp(words: List<HeardWord>, into: MutableList<TimedLine>, opens: Boolean = true) {
    val total = lengthOf(words)
    val best = if (total <= LONGEST) null else (1 until words.size).mapNotNull { at ->
        val left = lengthOf(words.subList(0, at))
        val right = lengthOf(words.subList(at, words.size))
        val lopsided = abs(left - right).toDouble() / total
        if (minOf(left, right) < SHORTEST) null else at to breakQuality(words[at - 1], words[at]) - lopsided
    }.maxByOrNull { it.second }
    if (best == null) {
        into += TimedLine(words.map { TimedWord(it.text, it.startMs, it.endMs) }, opens)
    } else {
        breakUp(words.subList(0, best.first), into, opens)
        breakUp(words.subList(best.first, words.size), into, opens = false)
    }
}

/** How natural it is to start a new line between two words. */
private fun breakQuality(before: HeardWord, after: HeardWord): Double {
    if (isTitle(before.text)) return -0.4
    val punctuation = when (ending(before.text)) {
        '.', '!', '?', '…' -> 1.0
        ';', ':', '—', '–' -> 0.9
        ',' -> 0.7
        else -> 0.0
    }
    val pause = if (after.startMs - before.endMs >= PAUSE_MS) 0.5 else 0.0
    val opener = if (after.text.lowercase() in OPENERS) 0.3 else 0.0
    val hanging = if (before.text.lowercase() in HANGING) 0.4 else 0.0
    return maxOf(punctuation, pause, opener) - hanging
}

private fun lengthOf(words: List<HeardWord>) = words.sumOf { it.text.length } + words.size - 1

private val TITLES = setOf(
    "Mr.", "Mrs.", "Ms.", "Dr.", "Prof.", "St.", "Rev.", "Gen.", "Capt.", "Lt.", "Sgt.", "Mme.", "Mlle.", "Hr.", "Fr.", "Sr.", "Sra.", "Dra.",
)

/** Whether [word] is a title before a name, whose full stop ends nothing: "Mr. Bennet". */
private fun isTitle(word: String) = word.trimStart('"', '\'', '“', '‘', '«', '(', '[') in TITLES

/** The last character of [word], looking inside closing quotes and brackets. */
internal fun ending(word: String): Char = word.trimEnd('"', '\'', '”', '’', ')', ']').lastOrNull() ?: ' '
