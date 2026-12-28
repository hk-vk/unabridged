package io.github.hkvk.unabridged.audible

import java.io.File
import java.time.LocalDate
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.flow
import kotlinx.coroutines.flow.emitAll
import kotlinx.coroutines.flow.flowOn
import kotlinx.coroutines.withContext
import kotlinx.serialization.KSerializer
import kotlinx.serialization.builtins.ListSerializer
import io.github.hkvk.unabridged.audible.bridge.ReleaseOrder as BridgeOrder

/**
 * Audible's store, in the listener's country. Each flow gives what was kept from
 * last time, if anything, then what is new, and ends. It throws an
 * [AudibleException] when there is neither.
 */
class Catalogue internal constructor(private val library: AudibleLibrary, private val covers: Covers) {
    @Volatile
    private var shelf: Shelf? = null

    internal fun open(shelf: Shelf) {
        this.shelf = shelf
    }

    internal fun close() {
        shelf = null
    }

    fun explore(): Flow<Explore> = kept("explore", Explore.serializer()) { shelf ->
        val explore = bridged { shelf.account.explore(today()) }
        Answer(explore.toExplore(), explore.complete)
    }

    /** Books that came out lately, in every language, of one [genre] or all. */
    fun releases(order: ReleaseOrder, genre: Genre? = null): Flow<List<BookDetails>> {
        val bridgeOrder = if (order == ReleaseOrder.Popular) BridgeOrder.POPULAR else BridgeOrder.NEWEST
        return kept("releases/${order.name}-${genre?.id ?: "all"}", books) { shelf ->
            Answer(bridged { shelf.account.releases(bridgeOrder, genre?.id, today()) }.map { it.toDetails() })
        }
    }

    /** A genre's books, best sellers first. */
    fun genre(genre: Genre): Flow<List<BookDetails>> = kept("genres/${genre.id}", books) { shelf ->
        Answer(bridged { shelf.account.genre(genre.id) }.map { it.toDetails() })
    }

    /** The store's books for what the listener typed. These aren't kept. */
    suspend fun search(words: String): List<BookDetails> = bridged { signedIn().account.search(words) }.map { it.toDetails() }

    /** Everything about any book. For one of the listener's own, what the library knows comes first. */
    fun details(asin: String): Flow<BookDetails> {
        val owned = library.books.value?.find { it.asin == asin }
        val file = if (owned != null) "owned/$asin" else "books/$asin"
        return kept(file, BookDetails.serializer(), owned?.details()) { shelf ->
            Answer(bridged { shelf.account.details(asin, owned != null) }.toDetails())
        }
    }

    /** The PDF a book comes with, fetched once. */
    suspend fun companionPdf(asin: String): File = withContext(Dispatchers.IO) {
        val shelf = signedIn()
        val file = shelf.pdf(asin)
        if (!file.exists()) bridged { shelf.account.companionPdf(asin, file.path) }
        file
    }

    /** The cover, about 500 pixels wide, or null when it can't be had now. */
    suspend fun cover(book: BookDetails): File? = cover(book.asin, book.coverUrl)

    /** The cover for [asin] at [address], or null when it can't be had now. */
    suspend fun cover(asin: String, address: String?): File? = covers.file(asin, address)

    /** The cover for a book's own page, over 1000 pixels wide when Audible has one. */
    suspend fun largeCover(book: BookDetails): File? = covers.large(book.asin, book.largeCoverUrl)

    private fun <T> kept(name: String, serializer: KSerializer<T>, instead: T? = null, fetch: suspend (Shelf) -> Answer<T>): Flow<T> =
        flow {
            val shelf = signedIn()
            emitAll(keptAnswer(shelf.answer(name, serializer), instead = instead) { fetch(shelf) })
        }.flowOn(Dispatchers.IO)

    private fun signedIn(): Shelf = shelf ?: throw AudibleException(Problem.SignedOut, "nobody is signed in")

    private companion object {
        val books = ListSerializer(BookDetails.serializer())

        /** Where the listener is. */
        fun today() = LocalDate.now().toString()
    }
}
