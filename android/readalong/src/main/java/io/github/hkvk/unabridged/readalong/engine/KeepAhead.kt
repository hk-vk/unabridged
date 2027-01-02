package io.github.hkvk.unabridged.readalong.engine

import java.io.IOException
import kotlin.coroutines.CoroutineContext
import kotlin.time.TimeSource
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.flow

/** The text so far. Unless there is enough of it already, [rest] or [problem] says why it isn't growing. */
data class Following(val text: TimedText, val rest: Rest?, val problem: IOException? = null)

/** Turns stretches of a book into text. */
internal interface Scribe {
    @Throws(IOException::class)
    suspend fun write(next: NextPiece): Piece

    /** Lets go of what it holds in memory, until the next stretch. */
    fun pause()
}

private const val LOOK_EVERY_MS = 1_000L

/** With less than this ready there is no time to rest; once 30s is ready, pace work to keep the phone cool. */
private const val ENOUGH_TO_REST_MS = 30_000L
private const val LONGEST_REST_MS = 10_000L
/** Once lookahead is ready, only backfill this far behind the listener so long chapters don't keep the CPU hot. */
private const val EARLIER_WINDOW_MS = 2 * 60_000L

/** After a problem it tries again this soon, then waits twice as long each time. */
private const val FIRST_RETRY_MS = 5_000L
private const val LAST_RETRY_MS = 60_000L

/**
 * Keeps the text of a book ahead of [place], and when that is done, fills in the chapter up to there. [chapterStarts]
 * is empty for a book that shouldn't be read back. While the player [needsPhone] it does nothing.
 */
internal fun keepAhead(
    saved: SavedText,
    partLengths: List<Long>,
    chapterStarts: List<Long>,
    rest: () -> Rest?,
    ahead: () -> Ahead,
    place: suspend () -> Long,
    needsPhone: Flow<Boolean>,
    scribe: Scribe,
    elsewhere: CoroutineContext,
    time: TimeSource = TimeSource.Monotonic,
    longestMs: Long = PIECE_MS,
    wholeBook: Boolean = false,
    isStale: () -> Boolean = { false },
): Flow<Following> = flow {
    // Stream JSONL straight into TimedPieces so raw HeardWords are never kept alongside broken lines.
    val pieces = saved.readBroken().sortedBy { it.fromMs }.toMutableList()
    var text = TimedText.ofBroken(pieces)
    var problem: IOException? = null
    var retryMs = FIRST_RETRY_MS
    var filling = true
    fun plan(at: Long): NextPiece? {
        val chapterStart = chapterStarts.lastOrNull { it <= at }
        if (wholeBook) {
            // Smart playhead-first whole-book expansion: forward from playhead to end of book,
            // then backfill earlier stretches from chapter start and earlier chapters.
            return nextPiece(text, at, partLengths, longestMs)
                ?: earlierPiece(text, chapterStart ?: 0L, at, partLengths, longestMs)
                ?: earlierPiece(text, 0L, at, partLengths, longestMs)
        }
        return when {
            filling || text.heardUntil(at) - at < ahead().refillBelowMs -> nextPiece(text, at, partLengths, longestMs)
            chapterStart != null -> earlierPiece(text, maxOf(chapterStart, at - EARLIER_WINDOW_MS), at, partLengths, longestMs)
            else -> null
        }
    }
    while (true) {
        if (isStale()) return@flow
        val resting = rest()
        if (resting != null) scribe.pause()
        emit(Following(text, resting, problem))
        // Planned only once there is room for it, as the listener may be somewhere else by then.
        needsPhone.first { !it }
        val at = place()
        val ready = text.heardUntil(at) - at
        val goal = ahead()
        if (ready >= goal.wantedMs) filling = false
        if (ready < goal.refillBelowMs) filling = true
        val next = if (resting == null) plan(at) else null
        if (next == null) {
            problem = null
            scribe.pause()
            delay(LOOK_EVERY_MS)
            continue
        }
        val began = time.markNow()
        try {
            var yieldedToPhone = false
            val piece = givingWay(
                elsewhere,
                { needsPhone.first { it }; yieldedToPhone = true },
                { untilJump(place) { plan(it) != next } },
            ) {
                scribe.write(next)
            }
            if (piece == null) {
                if (yieldedToPhone) scribe.pause()
                continue
            }
            if (isStale()) return@flow
            saved.add(piece)
            val broken = TimedPiece(piece.fromMs, piece.toMs, piece.lines)
            val atEnd = pieces.isEmpty() || pieces.last().fromMs <= broken.fromMs
            if (atEnd) {
                pieces.add(broken)
                text = text.appending(broken)
            } else {
                val insertAt = pieces.indexOfLast { it.fromMs <= broken.fromMs } + 1
                pieces.add(insertAt, broken)
                text = TimedText.ofBroken(pieces)
            }
            problem = null
            retryMs = FIRST_RETRY_MS
            if (goal.paced && text.heardUntil(at) - at >= ENOUGH_TO_REST_MS) {
                emit(Following(text, null, null))
                delay(began.elapsedNow().inWholeMilliseconds.coerceAtMost(LONGEST_REST_MS))
            }
        } catch (error: IOException) {
            problem = error
            scribe.pause()
            emit(Following(text, null, error))
            delay(retryMs)
            retryMs = minOf(retryMs * 2, LAST_RETRY_MS)
        }
    }
}

private const val WATCH_EVERY_MS = 500L

/** The furthest playback gets between two looks, at any speed and with some delay. */
private const val FURTHEST_MS = 5_000L

/** Returns once the listener has gone to a place that something else [matters] for. */
private suspend fun untilJump(place: suspend () -> Long, matters: (Long) -> Boolean) {
    var last = place()
    while (true) {
        delay(WATCH_EVERY_MS)
        val at = place()
        if (at - last !in -FURTHEST_MS..FURTHEST_MS && matters(at)) return
        last = at
    }
}
