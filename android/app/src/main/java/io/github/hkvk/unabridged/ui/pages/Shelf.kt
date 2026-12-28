package io.github.hkvk.unabridged.ui.pages

import androidx.compose.runtime.Immutable
import io.github.hkvk.unabridged.book.Book
import io.github.hkvk.unabridged.book.Place
import io.github.hkvk.unabridged.book.inProgress

private const val NEW_CARDS = 6

/** The library as the pages show it. */
@Immutable
data class Shelf(val books: List<Book>, val places: Map<String, Place>) {
    private val inProgress = books.inProgress(places)

    /** Whether there is a book to carry on with. */
    val started: Boolean = inProgress.isNotEmpty()

    /** The big cards: books in progress, or the newest ones when none is. */
    val cards: List<Book> = inProgress.ifEmpty { books.take(NEW_CARDS) }

    /** Books with every word of [query] in the title, author or narrator. */
    fun matching(query: String): List<Book> {
        val words = query.trim().lowercase().split(Regex("""\s+"""))
        return books.filter { book ->
            val about = "${book.title} ${book.author} ${book.narrator}".lowercase()
            words.all { it in about }
        }
    }
}
