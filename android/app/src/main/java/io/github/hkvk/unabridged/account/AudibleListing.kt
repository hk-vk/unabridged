package io.github.hkvk.unabridged.account

import io.github.hkvk.unabridged.audible.AudibleBook
import io.github.hkvk.unabridged.audible.Problem
import io.github.hkvk.unabridged.book.Listing
import io.github.hkvk.unabridged.book.Place

/** An Audible book as the pages list it. Audible doesn't say when it was last played, so it sorts behind those played here. */
fun AudibleBook.listed() = Listing(
    id = id,
    title = title,
    author = authors.joinToString(", ").ifEmpty { "Unknown author" },
    narrator = narrators.joinToString(", "),
    lengthMs = lengthMs,
    addedAt = addedAt,
    place = if (finished || progress > 0) Place((lengthMs * progress.toDouble()).toLong(), updatedAt = 0, finished) else null,
    book = null,
)

/** What went wrong with Audible, and what to do about it. */
fun Problem.inWords(): String = when (this) {
    Problem.SignedOut -> "Audible signed you out. Sign in again."
    Problem.Offline -> "No connection. Try again when you are online."
    Problem.Busy -> "Audible is busy. Try again in a minute."
    Problem.NotAvailable -> "Audible doesn't have this for your account."
    Problem.NoSpace -> "Your phone is out of space."
    Problem.WrongPage -> "That isn't the page Amazon ends on. Copy the address after you have signed in."
    Problem.WrongStore -> "Your account belongs to another Audible store. Cancel and choose that one."
    Problem.Other -> "Something went wrong with Audible. Try again."
}
