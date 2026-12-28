package io.github.hkvk.unabridged.book

import androidx.compose.runtime.Immutable

/**
 * A book as the pages list it, whether or not its audio is on this phone. One
 * from an account has no [book] until it has been downloaded.
 */
@Immutable
data class Listing(
    val id: String,
    val title: String,
    val author: String,
    val narrator: String,
    val lengthMs: Long,
    val addedAt: Long,
    /** Null for a book that hasn't been started. */
    val place: Place?,
    val book: Book?,
) {
    val inProgress: Boolean get() = place != null && !place.finished

    /** How far into the book the listener is. A finished book starts over. */
    val positionMs: Long get() = place?.takeUnless { it.finished }?.positionMs ?: 0

    val chapters: List<Chapter> get() = book?.chapters ?: listOf(Chapter(title, 0, lengthMs))
}

fun Book.listed(place: Place?) = Listing(id, title, author, narrator, durationMs, addedAt, place, this)
