package io.github.hkvk.unabridged.importing

import kotlin.math.abs
import kotlin.math.roundToLong
import kotlinx.serialization.SerializationException
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.doubleOrNull
import kotlinx.serialization.json.intOrNull

/** A text file beside the audio that may list its chapters. */
class ChapterFile(val name: String, val text: String)

val chapterFileTypes = setOf("txt", "html", "htm", "json", "cue")

/** The chapters [list] gives the book made of [files], or null when it isn't about this audio. */
fun marksIn(list: ChapterFile, files: List<AudioFile>): List<ChapterMark>? {
    val marks = if (list.name.endsWith(".cue", ignoreCase = true)) cueSheet(list.text, files)
    else libby(list.text, files) ?: libbyRip(list.text, files)
    return marks?.takeIf { it.size >= 2 }
}

/** The markers OverDrive puts in the tags of each of its MP3 files. */
fun overDriveMarks(xml: String): List<ChapterMark> = xml.split("<Marker>").drop(1).mapNotNull { marker ->
    val name = marker.substringAfter("<Name>", "").substringBefore("</Name>")
        .replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&amp;", "&")
    clockMs(marker.substringAfter("<Time>", "").substringBefore("</Time>"))?.let { ChapterMark(name.trim(), it) }
}

/** "1:02:03.5", "2:03.5" or "123.5" in milliseconds. */
private fun clockMs(text: String): Long? {
    val seconds = text.trim().split(':').fold(0.0) { sum, piece -> sum * 60 + (piece.trim().toDoubleOrNull() ?: return null) }
    return if (seconds.isFinite() && seconds >= 0) (seconds * 1000).roundToLong() else null
}

private fun startsOf(files: List<AudioFile>): List<Long> = files.runningFold(0L) { at, file -> at + file.lengthMs }.dropLast(1)

/**
 * Where each file a list names begins in this book. A list's own lengths, in seconds, win when they add up to the
 * book, as it then also fits a book joined into fewer files.
 */
private fun listedStarts(seconds: List<Double>, files: List<AudioFile>): List<Long>? {
    val totalMs = files.sumOf { it.lengthMs }.toDouble()
    val fits = seconds.all { it > 0 } && abs(seconds.sum() * 1000 - totalMs) <= maxOf(totalMs * 0.005, 5_000.0)
    if (fits) return seconds.runningFold(0.0) { at, length -> at + length * 1000 }.dropLast(1).map(Double::roundToLong)
    return if (seconds.size == files.size) startsOf(files) else null
}

/** The page Libby saves: `toc` points at "file.mp3#seconds", and `spine` lists the files in order with their lengths. */
private fun libby(text: String, files: List<AudioFile>): List<ChapterMark>? {
    val toc = jsonAfter(text, "toc") as? JsonArray ?: return null
    val spine = (jsonAfter(text, "spine") as? JsonArray).orEmpty()
    val names = spine.map { it.words("-odread-original-path") }
    // A spine that doesn't fit this audio belongs to another book.
    val starts = if (spine.isEmpty()) startsOf(files) else listedStarts(spine.map { it.number("audio-duration") ?: 0.0 }, files) ?: return null
    return flattened(toc).map { entry ->
        val path = entry.words("path")
        val file = path.substringBefore('#')
        // Without a spine, "…Part03.mp3" is the third file.
        val index = if (spine.isNotEmpty()) names.indexOf(file)
        else (file.substringBeforeLast('.').takeLastWhile { it in '0'..'9' }.toIntOrNull() ?: 0) - 1
        val offset = path.substringAfter('#', "0").toDoubleOrNull() ?: return null
        ChapterMark(entry.words("title"), (starts.getOrNull(index) ?: return null) + (offset * 1000).roundToLong())
    }
}

private fun flattened(entries: JsonArray): List<JsonElement> =
    entries.flatMap { entry -> listOf(entry) + (entry.at("contents") as? JsonArray)?.let(::flattened).orEmpty() }

/** LibbyRip's metadata.json: chapters of a title, the number of a file and a place in it. */
private fun libbyRip(text: String, files: List<AudioFile>): List<ChapterMark>? {
    val all = try {
        Json.parseToJsonElement(text)
    } catch (_: SerializationException) {
        return null
    }
    val chapters = all.at("chapters") as? JsonArray ?: return null
    val spine = (all.at("spine") as? JsonArray).orEmpty()
    val starts = if (spine.isEmpty()) startsOf(files) else listedStarts(spine.map { it.number("duration") ?: 0.0 }, files) ?: return null
    return chapters.map { chapter ->
        val start = starts.getOrNull((chapter.at("spine") as? JsonPrimitive)?.intOrNull ?: -1) ?: return null
        ChapterMark(chapter.words("title"), start + ((chapter.number("offset") ?: return null).coerceAtLeast(0.0) * 1000).roundToLong())
    }
}

/** A cue sheet's TRACK, TITLE and INDEX 01 lines, in the FILE they follow. */
private fun cueSheet(text: String, files: List<AudioFile>): List<ChapterMark>? {
    val starts = startsOf(files)
    var start: Long? = null
    var title = ""
    val marks = mutableListOf<ChapterMark>()
    for (line in text.lines().map(String::trim)) {
        val rest = line.substringAfter(' ', "").trim()
        when (line.substringBefore(' ').uppercase()) {
            "FILE" -> {
                val stem = rest.substringBeforeLast(' ').trim('"', ' ').substringAfterLast('/').substringAfterLast('\\').substringBeforeLast('.')
                val index = files.indexOfFirst { it.stem.equals(stem, ignoreCase = true) }
                start = starts.getOrNull(if (index < 0 && files.size == 1) 0 else index) ?: return null
            }
            "TRACK" -> title = ""
            "TITLE" -> title = rest.trim('"', ' ')
            "INDEX" -> if (rest.substringBefore(' ') == "01") {
                val time = rest.substringAfter(' ').trim().split(':').map { it.toLongOrNull() ?: return null }
                if (time.size != 3) return null
                val (minutes, seconds, frames) = time
                marks += ChapterMark(title, (start ?: return null) + (minutes * 60 + seconds) * 1000 + frames * 1000 / 75)
            }
        }
    }
    return marks
}

private fun JsonElement.at(key: String): JsonElement? = (this as? JsonObject)?.get(key)
private fun JsonElement.words(key: String): String = (at(key) as? JsonPrimitive)?.contentOrNull.orEmpty()
private fun JsonElement.number(key: String): Double? = (at(key) as? JsonPrimitive)?.doubleOrNull

/** The first list that follows `"key":` in a page that is not all JSON. */
private fun jsonAfter(text: String, key: String): JsonElement? =
    Regex("\"${Regex.escape(key)}\"\\s*:\\s*(?=\\[)").findAll(text).firstNotNullOfOrNull { found ->
        val start = found.range.last + 1
        val end = endOfList(text, start) ?: return@firstNotNullOfOrNull null
        try {
            Json.parseToJsonElement(text.substring(start, end))
        } catch (_: SerializationException) {
            null
        }
    }

/** Just past the bracket that closes the one at [start]. */
private fun endOfList(text: String, start: Int): Int? {
    var depth = 0
    var quoted = false
    var i = start
    while (i < text.length) {
        when (text[i]) {
            '\\' -> if (quoted) i++
            '"' -> quoted = !quoted
            '[', '{' -> if (!quoted) depth++
            ']', '}' -> if (!quoted && --depth == 0) return i + 1
        }
        i++
    }
    return null
}
