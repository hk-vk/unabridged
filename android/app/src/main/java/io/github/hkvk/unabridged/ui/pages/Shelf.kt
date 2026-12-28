package io.github.hkvk.unabridged.ui.pages

import androidx.compose.runtime.Immutable
import io.github.hkvk.unabridged.book.Book
import io.github.hkvk.unabridged.book.Listing
import io.github.hkvk.unabridged.book.Place
import io.github.hkvk.unabridged.book.listed

private const val NEW_CARDS = 6
private const val MOST_CARDS = 12

/** Every book the pages can show, newest first. */
@Immutable
data class Shelf(val books: List<Listing>) {
    private val inProgress = books.filter { it.inProgress }.sortedByDescending { it.place?.updatedAt }

    /** Whether there is a book to carry on with. */
    val started: Boolean = inProgress.isNotEmpty()

    /** The big cards: books in progress, or the newest ones when none is. */
    val cards: List<Listing> = if (started) inProgress.take(MOST_CARDS) else books.take(NEW_CARDS)

    /** Books with every word of [query] in the title, author or narrator. */
    fun matching(query: String): List<Listing> {
        val words = query.trim().lowercase().split(Regex("""\s+"""))
        return books.filter { book ->
            val about = "${book.title} ${book.author} ${book.narrator}".lowercase()
            words.all { it in about }
        }
    }
}

/** Puts the books on this phone together with the [account]'s. One that is in both is shown once, as it is on the phone. */
fun shelf(onPhone: List<Book>, places: Map<String, Place>, account: List<Listing>): Shelf {
    val ids = onPhone.mapTo(HashSet()) { it.id }
    val all = onPhone.map { it.listed(places[it.id]) } + account.filterNot { it.id in ids }
    return Shelf(all.sortedByDescending { it.addedAt })
}
