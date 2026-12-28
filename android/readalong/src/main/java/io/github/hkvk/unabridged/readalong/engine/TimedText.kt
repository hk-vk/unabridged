package io.github.hkvk.unabridged.readalong.engine

/** The words of a book transcribed so far, with the moment each is spoken, in order. */
class TimedText internal constructor(val lines: List<TimedLine>, private val heard: List<Stretch>) {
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
        internal const val SMALLEST_GAP_MS = 1_000L

        /** Puts [pieces] together. Stretches that nearly touch count as one, as such a gap holds no words. */
        internal fun of(pieces: List<Piece>): TimedText {
            val sorted = pieces.sortedBy { it.fromMs }
            val heard = mutableListOf<Stretch>()
            for (piece in sorted) {
                val last = heard.lastOrNull()
                if (last != null && piece.fromMs <= last.toMs + SMALLEST_GAP_MS) {
                    heard[heard.lastIndex] = Stretch(last.fromMs, maxOf(last.toMs, piece.toMs))
                } else {
                    heard += Stretch(piece.fromMs, piece.toMs)
                }
            }
            return TimedText(sorted.flatMap { it.lines }, heard)
        }
    }
}

data class TimedLine(val words: List<TimedWord>) {
    val startMs: Long get() = words.first().startMs

    /** The word being spoken at [positionMs], or -1 before the line starts. */
    fun wordAt(positionMs: Long): Int = lastStarted(words.size, positionMs) { words[it].startMs }
}

data class TimedWord(val text: String, val startMs: Long)

internal data class Stretch(val fromMs: Long, val toMs: Long)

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
