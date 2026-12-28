package io.github.hkvk.unabridged.readalong

import io.github.hkvk.unabridged.book.Book

/** A book's words with the moment each is spoken, in order. */
data class TimedText(val lines: List<TimedLine>) {
    /** The line being read at [positionMs], or the first one before any has started. */
    fun lineAt(positionMs: Long): Int = lastStarted(lines.size, positionMs) { lines[it].startMs }.coerceAtLeast(0)
}

data class TimedLine(val words: List<TimedWord>) {
    val startMs: Long get() = words.first().startMs

    /** The word being spoken at [positionMs], or -1 before the line starts. */
    fun wordAt(positionMs: Long): Int = lastStarted(words.size, positionMs) { words[it].startMs }
}

data class TimedWord(val text: String, val startMs: Long)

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

/** Where a book's text comes from. Null means the book has none, and read along stays hidden. */
fun interface TimedTextSource {
    suspend fun textFor(book: Book): TimedText?
}
