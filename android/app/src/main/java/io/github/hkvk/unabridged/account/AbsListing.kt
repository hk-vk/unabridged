package io.github.hkvk.unabridged.account

import io.github.hkvk.unabridged.audiobookshelf.AbsBook
import io.github.hkvk.unabridged.audiobookshelf.AbsDownload
import io.github.hkvk.unabridged.audiobookshelf.bridge.AbsPlaySession
import io.github.hkvk.unabridged.book.AudioPart
import io.github.hkvk.unabridged.book.Book
import io.github.hkvk.unabridged.book.Chapter
import io.github.hkvk.unabridged.book.Listing
import io.github.hkvk.unabridged.book.Place
import java.io.File

/** Maps an Audiobookshelf item into a [Listing] for Home/Library. */
fun AbsBook.listed(book: Book?, place: Place?, download: AbsDownload?): Listing = Listing(
    id = id,
    title = title,
    author = author.ifEmpty { "Unknown author" },
    narrator = narrator,
    lengthMs = book?.durationMs ?: durationMs,
    addedAt = addedAt,
    place = latestAbsPlace(place),
    book = book,
    absBook = this,
    absDownload = download,
)

/** Maps a streaming [AbsPlaySession] into a playable [Book] with multi-file [AudioPart]s and chapters. */
fun AbsBook.playedFromStream(session: AbsPlaySession, coverColor: Int): Book {
    val parts = session.tracks.map { AudioPart(it.url, it.durationMs.toLong()) }
    val chapList = session.chapters.ifEmpty { chapters }.map {
        Chapter(it.title, it.startMs.toLong(), (it.endMs - it.startMs).toLong().coerceAtLeast(0L))
    }
    return Book(
        id = id,
        title = title,
        author = author.ifEmpty { "Unknown author" },
        narrator = narrator,
        parts = parts,
        chapters = chapList.ifEmpty { listOf(Chapter(title, 0, session.durationMs.toLong().coerceAtLeast(durationMs))) },
        coverColor = coverColor,
        addedAt = addedAt,
    )
}

/** Maps downloaded local files for an Audiobookshelf book into a playable [Book]. */
fun AbsBook.playedFromFiles(files: List<String>, coverColor: Int): Book {
    val parts = files.map { path ->
        AudioPart(File(path).toURI().toString(), if (files.size == 1) durationMs else durationMs / files.size)
    }
    val chapList = chapters.map {
        Chapter(it.title, it.startMs.toLong(), (it.endMs - it.startMs).toLong().coerceAtLeast(0L))
    }
    return Book(
        id = id,
        title = title,
        author = author.ifEmpty { "Unknown author" },
        narrator = narrator,
        parts = parts,
        chapters = chapList.ifEmpty { listOf(Chapter(title, 0, durationMs)) },
        coverColor = coverColor,
        addedAt = addedAt,
    )
}

private fun AbsBook.latestAbsPlace(here: Place?): Place? {
    val heardHere = here?.updatedAt ?: 0L
    if (finished && (here == null || heardHere <= progressUpdatedAt)) {
        return Place(durationMs, maxOf(heardHere, progressUpdatedAt), finished = true)
    }
    if (progressUpdatedAt > heardHere && positionMs > 0L) {
        return Place(positionMs, progressUpdatedAt, finished = false)
    }
    return here ?: if (positionMs > 0L) Place(positionMs, progressUpdatedAt, finished = finished) else null
}
