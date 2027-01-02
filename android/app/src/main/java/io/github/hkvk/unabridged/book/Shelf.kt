package io.github.hkvk.unabridged.book

import androidx.compose.runtime.Immutable

private const val NEW_CARDS = 6
private const val MOST_CARDS = 12
private const val NEXT_BOOKS = 4

/** Every book the pages can show, newest first. */
@Immutable
data class Shelf(
    val books: List<Listing>,
    /** Podcast episodes currently in progress, surfaced on Home without cluttering Library. */
    val inProgressEpisodes: List<Listing> = emptyList(),
    val aside: SetAside = SetAside(),
) {
    /** The library as it is shown, without the books the listener hid. */
    val shown: List<Listing> = books.filterNot(aside::hides)

    val hidden: List<Listing> = books.filter(aside::hides)

    private val inProgress: List<Listing> = run {
        val bookIds = books.mapTo(HashSet()) { it.id }
        val activeBooks = books.filter { it.inProgress && !it.hasEpisodes }
        val activeEpisodes = inProgressEpisodes.filter { it.inProgress && !it.finished && it.id !in bookIds }
        val seenShows = HashSet<String>()
        (activeBooks + activeEpisodes)
            .sortedWith(
                compareByDescending<Listing> { it.place?.updatedAt ?: 0L }
                    .thenByDescending { it.publishedAtMs }
                    .thenByDescending { it.releaseDate.orEmpty() }
                    .thenBy { it.id },
            )
            .filter { item ->
                val parent = item.parentId
                parent.isNullOrEmpty() || seenShows.add(parent)
            }
            .filterNot { it.id in aside.removed || aside.hides(it) }
    }

    /** Whether there is a book or podcast episode to carry on with. */
    val started: Boolean = inProgress.isNotEmpty()

    /** The big cards: books/episodes in progress, or the newest ones when none is. */
    val cards: List<Listing> = if (started) inProgress.take(MOST_CARDS) else shown.take(NEW_CARDS)

    /** Whether the book or episode [id] is one to carry on with. */
    fun continues(id: String): Boolean = inProgress.any { it.id == id }

    /** Returns a shelf containing only books from [source], or this shelf if null (All books). */
    fun fromSource(source: BookSource?): Shelf =
        if (source == null) this
        else Shelf(
            books.filter { it.source == source },
            inProgressEpisodes.filter { it.source == source },
            aside,
        )

    /** What to go on to after the book [doneId]: books in progress, then ones not started. */
    fun upNext(doneId: String): List<Listing> =
        (inProgress + shown.filter { !it.inProgress && !it.finished && !it.hasEpisodes })
            .filter { it.id != doneId && !it.hasEpisodes }
            .take(NEXT_BOOKS)

    /** Books with every word of [query] in the title, author, narrator or series. A series by its whole name comes in its order. */
    fun matching(query: String): List<Listing> {
        val words = query.trim().lowercase().split(Regex("""\s+"""))
        val found = books.filter { book ->
            val about = "${book.title} ${book.author} ${book.narrator} ${book.series.joinToString(" ") { it.title }}".lowercase()
            words.all { it in about }
        }
        fun place(book: Listing) = book.series.find { it.title.equals(query.trim(), ignoreCase = true) }
        val (inSeries, others) = found.partition { place(it) != null }
        return inSeries.sortedBy { place(it)?.number?.toFloatOrNull() ?: Float.MAX_VALUE } + others
    }
}

/** Adds what the known podcast [episodes] tell: which are in progress, and which podcasts have one on this phone. */
fun Shelf.withEpisodes(episodes: Collection<Listing>): Shelf {
    val kept = episodes.filter { it.onPhone }.mapNotNullTo(HashSet()) { it.parentId }
    return copy(
        books = if (kept.isEmpty()) books else books.map { if (it.id in kept) it.copy(hasEpisodeOnPhone = true) else it },
        inProgressEpisodes = episodes.filter { it.inProgress && !it.finished },
    )
}

/** Puts the books on this phone together with the [account]'s. One that is in both is shown once, as it is on the phone. */
fun shelf(
    onPhone: List<Book>,
    places: Map<String, Place>,
    account: List<Listing>,
    extra: List<Listing> = emptyList(),
): Shelf {
    val ids = onPhone.mapTo(HashSet()) { it.id }
    val all = onPhone.map { it.listed(places[it.id]) } +
        account.filterNot { it.id in ids } +
        extra.filterNot { it.id in ids }
    return Shelf(all.sortedByDescending { it.addedAt })
}
