package io.github.hkvk.unabridged.account

import io.github.hkvk.unabridged.audible.Listening
import io.github.hkvk.unabridged.audiobookshelf.isAbsBookId
import io.github.hkvk.unabridged.book.Book
import io.github.hkvk.unabridged.book.Place
import io.github.hkvk.unabridged.book.Places

/** Where the player starts and leaves each book. Audible and Audiobookshelf books share their places with other devices. */
class AccountPlaces(
    private val places: Places,
    private val listening: Listening,
    private val heardAgain: HeardAgain,
    /** Optional hook for Audiobookshelf listening sync. */
    private val onAbsListening: (bookId: String, startAtMs: Long, endAtMs: Long, startPosMs: Long, endPosMs: Long, lengthMs: Long, speed: Float) -> Unit = { _, _, _, _, _, _, _ -> },
    /** Optional hook to seed local place from known Audiobookshelf server progress on first open. */
    private val onAbsSeedPlace: (Book) -> Long? = { null },
    /** Optional hook to check Audiobookshelf remote progress for two-device sync. */
    private val onAbsCheckRemote: (bookId: String) -> Unit = {},
    /** Optional hook to follow an already-detected Audiobookshelf remote place on resume. */
    private val onAbsFollow: (bookId: String) -> Long? = { null },
    /** Optional hook to sync periodic (30s) or paused-seek position saves to Audiobookshelf. */
    private val onAbsSave: (bookId: String, positionMs: Long, durationMs: Long) -> Unit = { _, _, _ -> },
    /** Returns `(finished, markedAt)` for an Audible ASIN, if known. */
    private val finishedState: (asin: String) -> Pair<Boolean, Long?>? = { null },
) {
    /** Where to start playing. Follows another device when only it moved, or starts at 0:00 if finished remotely. */
    fun startOf(book: Book): Long {
        if (isAbsBookId(book.id)) {
            val seeded = onAbsSeedPlace(book)
            onAbsCheckRemote(book.id)
            return seeded ?: places.startOf(book)
        }
        val asin = asinOf(book.id) ?: return places.startOf(book)
        val here = places.all.value[book.id]
        if (isFinishedRemotely(asin, here)) {
            if (here?.finished != true) places.finish(book.id, book.durationMs)
            return 0L
        }
        if (here == null || here.updatedAt == 0L) {
            val there = listening.takeOver(asin)
            if (there != null && here?.finished != true) places.startFrom(book, Place(there.positionMs, there.heardAt ?: 0))
        } else {
            val there = listening.follow(asin)
            if (there != null) places.save(book, there.positionMs)
        }
        listening.check(listOf(asin))
        return places.startOf(book)
    }

    /** Follows another device's newer place before resuming an already-loaded book (e.g. from lock screen or Bluetooth). */
    fun followIfMoved(book: Book): Long? {
        if (isAbsBookId(book.id)) {
            onAbsCheckRemote(book.id)
            val there = onAbsFollow(book.id) ?: return null
            places.save(book, there)
            return there.coerceIn(0, book.durationMs)
        }
        val asin = asinOf(book.id) ?: return null
        val here = places.all.value[book.id]
        if (isFinishedRemotely(asin, here)) return null
        val there = listening.follow(asin) ?: return null
        places.save(book, there.positionMs)
        return there.positionMs.coerceIn(0, book.durationMs)
    }

    private fun isFinishedRemotely(asin: String, here: Place?): Boolean {
        val (finished, markedAt) = finishedState(asin) ?: return false
        if (!finished) return false
        val listeningAgain = here != null && !here.finished && markedAt != null && here.updatedAt > markedAt
        return !listeningAgain
    }

    /** Tells Audible of places in [asins] that were heard here before it could be told. */
    fun catchUp(asins: List<String>) {
        val here = places.all.value
        listening.adopt(asins.mapNotNull { asin ->
            here["audible:$asin"]?.takeIf { it.updatedAt > 0 && it.positionMs > 0 && !it.finished }?.let { asin to it.positionMs }
        }.toMap())
    }

    /** Keeps where the listener got to. Audible hears of it within half a minute, or at once with [now]. */
    fun save(book: Book, positionMs: Long, now: Boolean) {
        // A book that was only opened wasn't listened to, and a finished one isn't started again.
        if (positionMs == places.startOf(book)) {
            // Still flush any throttled unsent place immediately on pause.
            if (now) asinOf(book.id)?.let(listening::flush)
            return
        }
        places.save(book, positionMs)
        if (isAbsBookId(book.id)) {
            onAbsSave(book.id, positionMs, book.durationMs)
            return
        }
        val asin = asinOf(book.id) ?: return
        listening.heard(asin, positionMs, now)
        if (!now) heardAgain.heard(asin)
    }

    /** Reports a completed listening segment for an Audible book toward daily listening time and streaks. */
    fun recordListening(
        book: Book,
        startAtMs: Long,
        endAtMs: Long,
        startPositionMs: Long,
        endPositionMs: Long,
        streaming: Boolean,
        online: Boolean,
        speed: Float,
    ) {
        val asin = asinOf(book.id)
        if (asin != null) {
            listening.recordListening(
                asin = asin,
                startAtMs = startAtMs,
                endAtMs = endAtMs,
                startPositionMs = startPositionMs,
                endPositionMs = endPositionMs,
                lengthMs = book.durationMs,
                timezone = java.util.TimeZone.getDefault().id,
                streaming = streaming,
                online = online,
                speed = speed,
            )
            return
        }
        onAbsListening(book.id, startAtMs, endAtMs, startPositionMs, endPositionMs, book.durationMs, speed)
    }
}

/** Audible's id for a book of the account, or null for one the listener added. */
fun asinOf(bookId: String): String? = bookId.removePrefix("audible:").takeIf { it != bookId }
