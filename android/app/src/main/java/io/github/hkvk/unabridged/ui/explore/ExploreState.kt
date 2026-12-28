package io.github.hkvk.unabridged.ui.explore

import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.grid.LazyGridState
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import io.github.hkvk.unabridged.account.Fetched
import io.github.hkvk.unabridged.audible.Account
import io.github.hkvk.unabridged.audible.BookDetails
import io.github.hkvk.unabridged.audible.Explore
import io.github.hkvk.unabridged.audible.Genre
import io.github.hkvk.unabridged.audible.ReleaseOrder

/** What Explore shows and where it is scrolled to, kept while another page shows. */
@Stable
class ExploreState {
    var front by mutableStateOf(Fetched<Explore>())
        private set
    val list = LazyListState()
    private var owner: Account? = null

    /** The list "See all" or a genre opened, over the front page. */
    var shelf by mutableStateOf<StoreShelf?>(null)
        private set

    fun seeReleases(order: ReleaseOrder) {
        shelf = StoreShelf(StoreChoice(order, language = front.value?.language))
    }

    fun seeGenre(genre: Genre) {
        shelf = StoreShelf(StoreChoice(order = null, genre))
    }

    fun closeShelf() {
        shelf = null
    }

    /** Forgets what was picked for someone else. */
    fun showFor(account: Account) {
        if (owner != null && owner != account) {
            front = Fetched()
            shelf = null
        }
        owner = account
    }
}

/** Which books of the store to list. Without an [order] they are the [genre]'s best sellers. */
data class StoreChoice(val order: ReleaseOrder?, val genre: Genre? = null, val language: String? = null)

@Stable
class StoreShelf(choice: StoreChoice, books: Fetched<List<BookDetails>> = Fetched()) {
    val title = if (choice.order == null) choice.genre?.name.orEmpty() else "New releases"

    var choice by mutableStateOf(choice)
        private set

    /** The books of the choice, in every language. */
    var books by mutableStateOf(books)
        private set
    var grid by mutableStateOf(LazyGridState())
        private set

    fun choose(next: StoreChoice) {
        if (next == choice) return
        // Audible sends every language at once, so a new one needs no asking.
        if (next.copy(language = choice.language) != choice) books = Fetched()
        grid = LazyGridState()
        choice = next
    }
}

/** The [books] in [language], or all of them without one. Audible may send one twice. */
fun inLanguage(books: List<BookDetails>, language: String?): List<BookDetails> =
    books.filter { language == null || it.language == language }.distinctBy { it.asin }
