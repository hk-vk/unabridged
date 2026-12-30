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

private const val PART_MS = 20L * 60L * 1000L

/** Builds chapters from server metadata, or splits chapterless long books into 20-minute parts. */
internal fun absChaptersOrParts(
    raw: List<io.github.hkvk.unabridged.audiobookshelf.bridge.AbsChapter>,
    title: String,
    durationMs: Long,
    splitLong: Boolean = true,
): List<Chapter> {
    val maxChapterEnd = raw.maxOfOrNull { maxOf(it.startMs, it.endMs).toLong() } ?: 0L
    val totalMs = maxOf(durationMs, maxChapterEnd)
    if (raw.isNotEmpty()) {
        return raw.mapIndexed { idx, c ->
            val start = c.startMs.toLong()
            val rawEnd = c.endMs.toLong()
            val end = when {
                rawEnd > start -> rawEnd
                idx + 1 < raw.size && raw[idx + 1].startMs.toLong() > start -> raw[idx + 1].startMs.toLong()
                else -> totalMs
            }
            Chapter(
                title = c.title.ifBlank { "Chapter ${idx + 1}" },
                startMs = start,
                lengthMs = (end - start).coerceAtLeast(0L),
            )
        }
    }
    if (splitLong && totalMs > PART_MS) {
        val count = ((totalMs + PART_MS - 1) / PART_MS).toInt()
        return (0 until count).map { i ->
            val start = i * PART_MS
            val len = (totalMs - start).coerceAtMost(PART_MS)
            Chapter("Part ${i + 1}", start, len)
        }
    }
    return listOf(Chapter(title, 0, totalMs))
}

/** Maps a streaming [AbsPlaySession] into a playable [Book] with multi-file [AudioPart]s and chapters. */
fun AbsBook.playedFromStream(session: AbsPlaySession, coverColor: Int): Book {
    val parts = session.tracks.map { AudioPart(it.url, it.durationMs.toLong()) }
    val partsTotal = parts.sumOf { it.lengthMs }
    val totalMs = maxOf(session.durationMs.toLong(), partsTotal, durationMs)
    val chapList = absChaptersOrParts(session.chapters.ifEmpty { chapters }, title, totalMs, splitLong = episodeId == null)
    return Book(
        id = id,
        title = title,
        author = author.ifEmpty { "Unknown author" },
        narrator = narrator,
        parts = parts,
        chapters = chapList,
        coverColor = coverColor,
        addedAt = addedAt,
    )
}

/** Maps downloaded local parts for an Audiobookshelf book into a playable [Book]. */
fun AbsBook.playedFromParts(downloaded: List<io.github.hkvk.unabridged.audiobookshelf.AbsDownloadedPart>, coverColor: Int): Book {
    val fallbackPartMs = if (downloaded.isNotEmpty()) durationMs / downloaded.size else durationMs
    val parts = downloaded.map { part ->
        val len = if (part.durationMs > 0L) part.durationMs else fallbackPartMs
        AudioPart(File(part.path).toURI().toString(), len)
    }
    val totalMs = parts.sumOf { it.lengthMs }.coerceAtLeast(durationMs)
    val chapList = absChaptersOrParts(chapters, title, totalMs, splitLong = episodeId == null)
    return Book(
        id = id,
        title = title,
        author = author.ifEmpty { "Unknown author" },
        narrator = narrator,
        parts = parts,
        chapters = chapList,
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
