package io.github.hkvk.unabridged.account

import io.github.hkvk.unabridged.audible.BookDetails
import io.github.hkvk.unabridged.audible.Catalogue
import java.io.File
import java.util.concurrent.ConcurrentHashMap

/** Books of Audible's store that the pages have shown, so their covers are found by id like any other book's. */
class StoreBooks(private val catalogue: Catalogue) {
    private val seen = ConcurrentHashMap<String, BookDetails>()

    fun saw(books: Iterable<BookDetails>) = books.forEach { seen[it.bookId] = it }

    suspend fun cover(id: String): File? = seen[id]?.let { catalogue.cover(it) }
}

/** The id the book has here once the listener owns it. */
val BookDetails.bookId: String get() = "audible:$asin"
