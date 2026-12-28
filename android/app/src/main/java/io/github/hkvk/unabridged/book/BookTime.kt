package io.github.hkvk.unabridged.book

import kotlin.math.roundToInt
import kotlin.math.roundToLong

/** A place inside one of a book's files. */
data class PartPlace(val index: Int, val offsetMs: Long)

fun Book.chapterIndexAt(positionMs: Long): Int =
    chapters.indexOfLast { it.startMs <= positionMs }.coerceAtLeast(0)

fun Book.partPlaceAt(positionMs: Long): PartPlace {
    var left = positionMs.coerceIn(0, durationMs)
    parts.forEachIndexed { index, part ->
        if (left < part.lengthMs || index == parts.lastIndex) return PartPlace(index, left)
        left -= part.lengthMs
    }
    return PartPlace(0, 0)
}

fun Book.positionOf(partIndex: Int, offsetMs: Long): Long =
    parts.take(partIndex).sumOf { it.lengthMs } + offsetMs

/** How much of the chapter is behind [positionMs], from 0 to 1. */
fun Chapter.fractionAt(positionMs: Long): Float =
    if (lengthMs <= 0) 0f else ((positionMs - startMs).toFloat() / lengthMs).coerceIn(0f, 1f)

fun percent(positionMs: Long, lengthMs: Long): String = "${(positionMs * 100f / lengthMs.coerceAtLeast(1)).roundToInt()}%"

fun timeLeft(positionMs: Long, lengthMs: Long, speed: Float): String =
    "${spokenTime(((lengthMs - positionMs) / speed).roundToLong())} left"

/** "6 hr 12 min", and never less than a minute. */
fun spokenTime(ms: Long): String {
    val minutes = (ms / 60_000f).roundToInt().coerceAtLeast(1)
    val (hours, rest) = minutes / 60 to minutes % 60
    return when {
        hours == 0 -> "$rest min"
        rest == 0 -> "$hours hr"
        else -> "$hours hr $rest min"
    }
}

/** "20:19", or "1:02:03" from an hour up. */
fun clockTime(ms: Long): String {
    val seconds = ms.coerceAtLeast(0) / 1000
    val tail = "%02d".format(seconds % 60)
    return if (seconds < 3600) "${seconds / 60}:$tail"
    else "${seconds / 3600}:${"%02d".format(seconds / 60 % 60)}:$tail"
}
