package io.github.hkvk.unabridged.importing

import io.github.hkvk.unabridged.book.Chapter

/** A chapter start as a file states it. */
data class ChapterMark(val title: String, val startMs: Long)

private const val PART_MS = 20 * 60 * 1000L

/**
 * Turns chapter starts into chapters that cover the whole length without gaps.
 * Audio before the first start belongs to the first chapter.
 */
fun placeChapters(marks: List<ChapterMark>, totalMs: Long): List<Chapter> {
    val starts = marks.filter { it.startMs < totalMs }.sortedBy { it.startMs }.distinctBy { it.startMs }
    val chapters = starts.mapIndexed { i, mark ->
        val start = if (i == 0) 0 else mark.startMs
        val end = starts.getOrNull(i + 1)?.startMs ?: totalMs
        Chapter(mark.title.trim().ifEmpty { "Chapter ${i + 1}" }, start, end - start)
    }
    return mergeContinued(chapters)
}

/** Joins a chapter with its "(continued)" neighbour, a chapter split across files. */
fun mergeContinued(chapters: List<Chapter>): List<Chapter> =
    chapters.fold(emptyList()) { merged, chapter ->
        val last = merged.lastOrNull()
        if (last != null && baseTitle(last.title) == baseTitle(chapter.title)) {
            merged.dropLast(1) + last.copy(lengthMs = last.lengthMs + chapter.lengthMs)
        } else {
            merged + chapter
        }
    }

private val continued = Regex("""[ \-,:]*(\(continued\)|\(cont\.?\)|continued|cont\.)$""")

private fun baseTitle(title: String) = title.trim().lowercase().replace(continued, "")

/** Even 20-minute parts, for a file that lists no chapters. */
fun evenParts(totalMs: Long): List<Chapter> {
    val count = ((totalMs + PART_MS - 1) / PART_MS).coerceAtLeast(1)
    return List(count.toInt()) { i ->
        val start = i * PART_MS
        Chapter("Part ${i + 1}", start, minOf(PART_MS, totalMs - start))
    }
}

private val trackNumber = Regex("""^\d{1,3}(?=$|[ ._)-])[ ._)-]*""")

/**
 * A chapter name from a track title or file name, without the track number,
 * book title and author that many rips repeat in every file.
 */
fun tidyTitle(raw: String, album: String, author: String): String =
    raw.split(" - ")
        .map { it.trim().replace(trackNumber, "") }
        .filterNot { it.isEmpty() || it.equals(album, ignoreCase = true) || it.equals(author, ignoreCase = true) }
        .joinToString(" - ")
