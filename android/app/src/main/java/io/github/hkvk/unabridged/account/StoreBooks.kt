package io.github.hkvk.unabridged.account

import android.util.LruCache
import io.github.hkvk.unabridged.audible.BookDetails
import io.github.hkvk.unabridged.audible.Catalogue
import java.io.File

/** More than the longest pages show together. A book that falls out loses its cover. */
private const val MAX_SEEN = 2_000

/** Books of Audible's store that the pages have shown, so their covers are found by id like any other book's. */
class StoreBooks(private val catalogue: Catalogue) {
    // Only the ASIN and cover address are needed, not the full BookDetails with long descriptions.
    private val seen = LruCache<String, Pair<String, String?>>(MAX_SEEN)

    fun saw(books: Iterable<BookDetails>) = books.forEach { seen.put(it.bookId, it.asin to it.coverUrl) }

    suspend fun cover(id: String): File? = seen[id]?.let { (asin, url) -> catalogue.cover(asin, url) }
}

/** The id the book has here once the listener owns it. */
val BookDetails.bookId: String get() = "audible:$asin"
