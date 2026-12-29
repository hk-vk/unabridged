package io.github.hkvk.unabridged

import io.github.hkvk.unabridged.book.AudioPart
import io.github.hkvk.unabridged.book.Book
import io.github.hkvk.unabridged.book.Chapter

const val MINUTE = 60_000L

/** Two files of 30 and 20 minutes, with chapters of 10, 25 and 15 minutes across them. */
val testBook = Book(
    id = "test",
    title = "A Test Book",
    author = "Sample Author",
    narrator = "Sample Narrator",
    parts = listOf(AudioPart("one", 30 * MINUTE), AudioPart("two", 20 * MINUTE)),
    chapters = listOf(
        Chapter("Opening", 0, 10 * MINUTE),
        Chapter("Middle", 10 * MINUTE, 25 * MINUTE),
        Chapter("Closing", 35 * MINUTE, 15 * MINUTE),
    ),
    coverColor = 0,
    addedAt = 1,
)
