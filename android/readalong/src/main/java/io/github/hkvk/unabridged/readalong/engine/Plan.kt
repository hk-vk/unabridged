package io.github.hkvk.unabridged.readalong.engine

/** How far before the listening place to start, so the sentence being read is caught whole. */
private const val LEAD_IN_MS = 6_000L

/** The first piece is short, so there is something to read soon. */
private const val FIRST_PIECE_MS = 20_000L
internal const val PIECE_MS = 30_000L

/** Takes the English model a third less memory of its own, and is as accurate. Whisper makes many more mistakes with it. */
internal const val SHORT_PIECE_MS = 15_000L

/** What to transcribe next. [open] when it may end a little earlier, at a pause. */
internal data class NextPiece(val part: Int, val partStartMs: Long, val fromMs: Long, val toMs: Long, val open: Boolean)

/**
 * How much text to have ready after the listening place, and when to go and make more. A streamed book is fetched as
 * far. When it is [paced], the phone rests as long as it works, so it doesn't get hot in the hand.
 */
internal data class Ahead(val wantedMs: Long, val refillBelowMs: Long, val paced: Boolean) {
    companion object {
        /** Work comes in shorter bursts on battery so the phone stays cool while keeping plenty of text ahead. */
        val OnBattery = Ahead(wantedMs = 5 * 60_000L, refillBelowMs = 2 * 60_000L, paced = true)
        val Charging = Ahead(wantedMs = 30 * 60_000L, refillBelowMs = 10 * 60_000L, paced = false)

        /** Where data costs money, hardly more is fetched than the player fetches for itself. */
        val OnMeteredData = Ahead(wantedMs = 2 * 60_000L, refillBelowMs = 60_000L, paced = true)

        /** A phone that is getting warm does only what is about to be read. */
        val Warm = OnMeteredData
    }
}

/**
 * The first stretch without text from [placeMs] on, never across two files. What the listener has already passed is
 * left out, so falling behind doesn't mean staying behind. Null at the end of the book.
 */
internal fun nextPiece(text: TimedText, placeMs: Long, partLengths: List<Long>, longestMs: Long = PIECE_MS): NextPiece? {
    val here = text.covers(placeMs)
    val from = if (here) placeMs else (placeMs - LEAD_IN_MS).coerceAtLeast(0)
    return firstWithout(text, from, if (here) longestMs else minOf(FIRST_PIECE_MS, longestMs), partLengths)
}

/** The first stretch without text between [fromMs] and [placeMs], for whoever reads or searches back. */
internal fun earlierPiece(
    text: TimedText,
    fromMs: Long,
    placeMs: Long,
    partLengths: List<Long>,
    longestMs: Long = PIECE_MS,
): NextPiece? = firstWithout(text, fromMs, longestMs, partLengths)?.takeIf { it.fromMs < placeMs }

private fun firstWithout(text: TimedText, fromMs: Long, lengthMs: Long, partLengths: List<Long>): NextPiece? {
    var from = fromMs
    var partStart = 0L
    for ((part, length) in partLengths.withIndex()) {
        val partEnd = partStart + length
        from = text.heardUntil(maxOf(from, partStart))
        if (from < partEnd - TimedText.SMALLEST_GAP_MS) {
            val limit = minOf(partEnd, text.nextHeard(from) ?: Long.MAX_VALUE)
            val wanted = from + lengthMs
            return NextPiece(part, partStart, from, minOf(limit, wanted), open = wanted < limit)
        }
        partStart = partEnd
    }
    return null
}
