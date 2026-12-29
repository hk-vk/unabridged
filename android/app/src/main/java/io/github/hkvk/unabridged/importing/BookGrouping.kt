package io.github.hkvk.unabridged.importing

import io.github.hkvk.unabridged.book.AudioPart
import io.github.hkvk.unabridged.book.Chapter
import java.security.MessageDigest

/** What a group of files says about the book they make up. */
class BookDraft(
    val id: String,
    val title: String,
    val author: String,
    val narrator: String,
    val parts: List<AudioPart>,
    val chapters: List<Chapter>,
    val artwork: ByteArray?,
    /** The files, or a list beside them, name the chapters. Separate books usually have that. */
    val namesChapters: Boolean,
)

/** Sorts files into books: files of one album, or numbered files side by side, are one book. */
fun draftBooks(
    files: List<AudioFile>,
    /** What stands beside the audio in a folder and may list its chapters. */
    lists: (folder: String) -> Sequence<ChapterFile> = { emptySequence() },
): List<BookDraft> = files.groupBy { it.folder to bookKey(it) }.values.map { draftBook(it, lists) }

/** Files from one folder that became several books, though they may be one cut up. */
class MaybeOne(val folder: String, val files: List<AudioFile>, val bookIds: List<String>)

/** As the desktop app asks: only about books without an album or chapters of their own. */
fun maybeOne(files: List<AudioFile>, books: List<BookDraft>): List<MaybeOne> {
    val byUri = files.associateBy { it.uri }
    return books.filterNot { it.namesChapters }
        .map { book -> book to book.parts.map { byUri.getValue(it.uri) } }
        .filter { (_, own) -> own.all { it.album.isEmpty() } }
        .groupBy { (_, own) -> own.first().folder }
        .filterValues { it.size > 1 }
        .map { (folder, all) -> MaybeOne(folderName(folder), all.flatMap { it.second }, all.map { it.first.id }) }
}

/** The one book these files make up, named after their folder. */
fun combined(maybe: MaybeOne): BookDraft = draftBook(maybe.files, { emptySequence() }, maybe.folder)

/** Android names a folder by its path, after the storage it is on. */
private fun folderName(folder: String) = folder.substringAfterLast('/').substringAfterLast(':')

private fun bookKey(file: AudioFile): String {
    val series = file.stem.replace(digits, "#")
    return when {
        file.album.isNotEmpty() -> "album:${file.album.lowercase()}"
        file.marks.size > 1 || series == file.stem -> "file:${file.uri}"
        else -> "series:${series.lowercase()}"
    }
}

private val digits = Regex("""\d+""")

private fun draftBook(group: List<AudioFile>, lists: (String) -> Sequence<ChapterFile>, name: String = ""): BookDraft {
    val files = group.sortedWith(compareBy({ it.disc }, { it.track }, { naturalKey(it.name) }))
    val first = files.first()
    val title = if (files.size == 1) first.title.ifEmpty { first.album }.ifEmpty { first.stem }
    else name.ifEmpty { first.album }.ifEmpty { first.stem.replace(digits, "").trim(' ', '-', '_', '.') }
        .ifEmpty { folderName(first.folder) }.ifEmpty { first.stem }
    val listed = chaptersBeside(files, lists)
    return BookDraft(
        id = contentId(files),
        title = title,
        author = files.firstNotNullOfOrNull { it.author.ifEmpty { null } }.orEmpty(),
        narrator = files.firstNotNullOfOrNull { it.narrator.ifEmpty { null } }.orEmpty(),
        parts = files.map { AudioPart(it.uri, it.lengthMs) },
        chapters = listed ?: if (files.size == 1) chaptersInside(first) else chaptersAcross(files),
        artwork = files.firstNotNullOfOrNull { it.artwork },
        namesChapters = listed != null || files.any { it.marks.size > 1 },
    )
}

/** From a list in the same folder, for audio that has no chapters of its own. */
private fun chaptersBeside(files: List<AudioFile>, lists: (String) -> Sequence<ChapterFile>): List<Chapter>? {
    if (files.any { it.marks.size > 1 }) return null
    return lists(files.first().folder).firstNotNullOfOrNull { list ->
        marksIn(list, files)?.let { placeChapters(it, files.sumOf(AudioFile::lengthMs)) }?.takeIf { it.size > 1 }
    }
}

private fun chaptersInside(file: AudioFile): List<Chapter> =
    if (file.marks.size > 1) placeChapters(file.marks, file.lengthMs) else evenParts(file.lengthMs)

/** Each file's own chapters where it has them, otherwise one chapter for each file. */
private fun chaptersAcross(files: List<AudioFile>): List<Chapter> {
    var start = 0L
    val chapters = files.flatMapIndexed { i, file ->
        val inside = if (file.marks.size > 1) {
            placeChapters(file.marks, file.lengthMs)
        } else {
            val name = file.title.takeUnless { it.isEmpty() || it.equals(file.album, ignoreCase = true) } ?: file.stem
            val title = tidyTitle(name, file.album, file.author).ifEmpty { "Chapter ${i + 1}" }
            listOf(Chapter(title, 0, file.lengthMs))
        }
        inside.map { it.copy(startMs = it.startMs + start) }.also { start += file.lengthMs }
    }
    return mergeContinued(chapters)
}

/** Pads numbers so "Chapter 2" sorts before "Chapter 10". */
fun naturalKey(name: String): String =
    name.lowercase().replace(digits) { it.value.padStart(12, '0') }

/** The same files always make the same book, so adding them again keeps the saved place. */
private fun contentId(files: List<AudioFile>): String {
    val digest = MessageDigest.getInstance("SHA-256")
    files.forEach { digest.update("${it.name}\u0000${it.size}\u0000${it.lengthMs}\n".toByteArray()) }
    return "local-" + digest.digest().take(10).joinToString("") { "%02x".format(it) }
}
