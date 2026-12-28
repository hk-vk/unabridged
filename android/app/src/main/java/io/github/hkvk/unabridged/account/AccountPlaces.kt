package io.github.hkvk.unabridged.account

import io.github.hkvk.unabridged.audible.Listening
import io.github.hkvk.unabridged.book.Book
import io.github.hkvk.unabridged.book.Place
import io.github.hkvk.unabridged.book.Places

/** Where the player starts and leaves each book. Audible's books share their places with the listener's other devices. */
class AccountPlaces(private val places: Places, private val listening: Listening, private val heardAgain: HeardAgain) {
    /** Where to start playing. A book never heard on this phone starts where another device left it. */
    fun startOf(book: Book): Long {
        val asin = asinOf(book.id) ?: return places.startOf(book)
        val here = places.all.value[book.id]
        if (here == null || here.updatedAt == 0L) {
            val there = listening.takeOver(asin)
            if (there != null && here?.finished != true) places.startFrom(book, Place(there.positionMs, there.heardAt ?: 0))
        }
        listening.check(listOf(asin))
        return places.startOf(book)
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
        if (positionMs == places.startOf(book)) return
        places.save(book, positionMs)
        val asin = asinOf(book.id) ?: return
        listening.heard(asin, positionMs, now)
        if (!now) heardAgain.heard(asin)
    }
}

/** Audible's id for a book of the account, or null for one the listener added. */
fun asinOf(bookId: String): String? = bookId.removePrefix("audible:").takeIf { it != bookId }
