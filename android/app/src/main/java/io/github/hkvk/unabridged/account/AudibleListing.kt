package io.github.hkvk.unabridged.account

import io.github.hkvk.unabridged.audible.AudibleBook
import io.github.hkvk.unabridged.audible.Download
import io.github.hkvk.unabridged.audible.Playable
import io.github.hkvk.unabridged.audible.Problem
import io.github.hkvk.unabridged.book.AudioPart
import io.github.hkvk.unabridged.book.Book
import io.github.hkvk.unabridged.book.Chapter
import io.github.hkvk.unabridged.book.Listing
import io.github.hkvk.unabridged.book.Place

/** The book as the pages list it. [book] is the same one once it is on this phone, and [place] is where it was left here. */
fun AudibleBook.listed(book: Book?, place: Place?, download: Download?) = Listing(
    id = id,
    title = title,
    author = author,
    narrator = narrators.joinToString(", "),
    lengthMs = book?.durationMs ?: lengthMs,
    addedAt = addedAt,
    place = place ?: placeInAccount(book?.durationMs ?: lengthMs),
    book = book,
    audible = this,
    download = download,
)

/** The book as the player knows it, once its audio is on this phone. */
fun AudibleBook.playedFrom(audio: Playable, coverColor: Int) = Book(
    id = id,
    title = title,
    author = author,
    narrator = narrators.joinToString(", "),
    parts = listOf(AudioPart(audio.uri, audio.lengthMs)),
    chapters = audio.chapters.map { Chapter(it.title, it.startMs, it.lengthMs) },
    coverColor = coverColor,
    addedAt = addedAt,
)

/** Where Audible says the listener is. It doesn't say when, so these sort behind the books played here. */
fun AudibleBook.placeInAccount(lengthMs: Long): Place? =
    if (finished || progress > 0) Place((lengthMs * progress.toDouble()).toLong(), updatedAt = 0, finished) else null

private val AudibleBook.author: String get() = authors.joinToString(", ").ifEmpty { "Unknown author" }

/** What went wrong with Audible, and what to do about it. */
fun Problem.inWords(): String = when (this) {
    Problem.SignedOut -> "Audible signed you out. Sign in again."
    Problem.Offline -> "No connection. Try again when you are online."
    Problem.Busy -> "Audible is busy. Try again in a minute."
    Problem.NotAvailable -> "Audible doesn't have this for your account."
    Problem.NoSpace -> "Your phone is out of space."
    Problem.WrongPage -> "That isn't the page Amazon ends on. Copy the address after you have signed in."
    Problem.WrongStore -> "Your account belongs to another Audible store. Cancel and choose that one."
    Problem.NoBrowser -> "Signing in needs a web browser on this phone."
    Problem.Other -> "Something went wrong with Audible. Try again."
}
