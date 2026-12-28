package io.github.hkvk.unabridged.readalong.engine

/** The words of a book transcribed so far, with the moment each is spoken, in order. */
class TimedText internal constructor(val lines: List<TimedLine>, private val heard: List<Stretch>) {
    /** The same text with a line for each sentence, however long. */
    fun bySentence(): TimedText {
        val sentences = mutableListOf<TimedLine>()
        for (line in lines) {
            if (line.opens || sentences.isEmpty()) sentences += line else sentences[sentences.lastIndex] = sentences.last() + line
        }
        return TimedText(sentences, heard)
    }

    /** The line being read at [positionMs], or the first one before any has started. */
    fun lineAt(positionMs: Long): Int = lastStarted(lines.size, positionMs) { lines[it].startMs }.coerceAtLeast(0)

    /** Whether the narration at [positionMs] was transcribed, even if nobody speaks there. */
    fun covers(positionMs: Long): Boolean = positionMs < heardUntil(positionMs)

    /** Where the text that includes [positionMs] ends, or [positionMs] itself when it isn't there yet. */
    fun heardUntil(positionMs: Long): Long {
        val index = lastStarted(heard.size, positionMs) { heard[it].fromMs }
        return if (index < 0) positionMs else maxOf(positionMs, heard[index].toMs)
    }

    /** Where the next text after [positionMs] begins. */
    internal fun nextHeard(positionMs: Long): Long? = heard.firstOrNull { it.fromMs > positionMs }?.fromMs

    companion object {
        val Empty = TimedText(emptyList(), emptyList())

        /** Text made up by hand, which is all there is up to [untilMs]. */
        fun of(lines: List<TimedLine>, untilMs: Long) = TimedText(lines, listOf(Stretch(0, untilMs)))

        internal const val SMALLEST_GAP_MS = 1_000L

        /** Puts [pieces] together. Stretches that nearly touch count as one, as such a gap holds no words. */
        internal fun of(pieces: List<Piece>): TimedText =
            ofBroken(pieces.sortedBy { it.fromMs }.map { TimedPiece(it.fromMs, it.toMs, it.lines) })

        /** Like [of], from pieces already sorted by [TimedPiece.fromMs] and broken into lines (no raw words retained). */
        internal fun ofBroken(sorted: List<TimedPiece>): TimedText {
            val heard = mutableListOf<Stretch>()
            val lines = mutableListOf<TimedLine>()
            for (piece in sorted) {
                val last = heard.lastOrNull()
                val goesOn = last != null && piece.fromMs <= last.toMs + SMALLEST_GAP_MS
                val cutsSentence = goesOn && lines.lastOrNull()?.closes == false
                piece.lines.forEachIndexed { index, line -> lines += if (index == 0 && cutsSentence) line.copy(opens = false) else line }
                if (last != null && goesOn) {
                    heard[heard.lastIndex] = Stretch(last.fromMs, maxOf(last.toMs, piece.toMs))
                } else {
                    heard += Stretch(piece.fromMs, piece.toMs)
                }
            }
            return TimedText(lines, heard)
        }
    }
}

/** [opens] when a sentence starts with it. A long sentence takes several lines. */
data class TimedLine(val words: List<TimedWord>, val opens: Boolean = true) {
    val startMs: Long get() = words.first().startMs

    val text: String by lazy(LazyThreadSafetyMode.PUBLICATION) { words.joinToString(" ") { it.text } }

    /** Whether a sentence stops with it, and not only the audio it was written from. */
    internal val closes: Boolean get() = ending(words.last().text) in SENTENCE_ENDS

    operator fun plus(next: TimedLine) = TimedLine(words + next.words, opens)

    /** The word being spoken at [positionMs], or -1 before the line starts. */
    fun wordAt(positionMs: Long): Int = lastStarted(words.size, positionMs) { words[it].startMs }
}

data class TimedWord(val text: String, val startMs: Long, val endMs: Long)

internal data class Stretch(val fromMs: Long, val toMs: Long)

/** A transcribed stretch kept only as broken lines, so raw [HeardWord]s can be freed right away. */
internal class TimedPiece(val fromMs: Long, val toMs: Long, val lines: List<TimedLine>)

/** The last of [count] starts, which are in order, at or before [positionMs]; -1 when there is none. */
private inline fun lastStarted(count: Int, positionMs: Long, startOf: (Int) -> Long): Int {
    var low = 0
    var high = count
    while (low < high) {
        val middle = (low + high) / 2
        if (startOf(middle) <= positionMs) low = middle + 1 else high = middle
    }
    return low - 1
}
