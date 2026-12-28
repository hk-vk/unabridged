package io.github.hkvk.unabridged.ui.pages

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import com.kyant.backdrop.Backdrop
import io.github.hkvk.unabridged.account.bookId
import io.github.hkvk.unabridged.account.inWords
import io.github.hkvk.unabridged.audible.BookDetails
import io.github.hkvk.unabridged.audible.languageLabel
import io.github.hkvk.unabridged.audible.languagesOf
import io.github.hkvk.unabridged.book.Listing
import io.github.hkvk.unabridged.book.Shelf
import io.github.hkvk.unabridged.book.spokenTime
import io.github.hkvk.unabridged.theme.LocalPageColors
import io.github.hkvk.unabridged.theme.Type
import io.github.hkvk.unabridged.ui.BookActions
import io.github.hkvk.unabridged.ui.kit.ChoiceButton
import io.github.hkvk.unabridged.ui.kit.Text
import io.github.hkvk.unabridged.ui.loading.SearchSkeleton
import io.github.hkvk.unabridged.ui.loading.WorkingArc

/** Which kinds of audio Search shows. Defaults to regular audiobooks so podcasts and shows stay out of the way. */
enum class SearchFilter(val label: String) {
    Audiobooks("Audiobooks"),
    All("All"),
    Included("Included"),
    Podcasts("Podcasts");

    fun keepsOwned(book: Listing): Boolean = when (this) {
        Audiobooks -> book.audible?.podcast != true
        All -> true
        Included -> false
        Podcasts -> book.audible?.podcast == true
    }

    fun keepsStore(book: BookDetails): Boolean = when (this) {
        Audiobooks -> book.audiobook
        All -> true
        Included -> book.audiobook && book.included
        Podcasts -> book.podcast
    }
}

/** Filters store results by [filter] and an optional [language]. */
fun filterStoreResults(books: List<BookDetails>, filter: SearchFilter, language: String?): List<BookDetails> =
    books.filter { filter.keepsStore(it) && (language == null || it.language == language) }

/** Short metadata line under a store search result: duration, Included, or non-book kind. */
fun storeResultNote(book: BookDetails): String? {
    val parts = buildList {
        if (book.podcast) add("Podcast")
        else if (!book.audiobook) add("Other audio")
        val length = book.lengthMs
        if (length != null && length > 0L) add(spokenTime(length))
        if (book.included) add("Included")
    }
    return parts.takeIf { it.isNotEmpty() }?.joinToString(" · ")
}

/** The listener's own books that match, then what Audible's store has beside them. */
@Composable
fun SearchPage(
    shelf: Shelf,
    whyEmpty: Emptiness,
    query: String,
    store: StoreSearch,
    edges: PageEdges,
    glassBehind: Backdrop,
    actions: BookActions,
    refreshing: Boolean,
) {
    var filter by remember { mutableStateOf(SearchFilter.Audiobooks) }
    var language by remember { mutableStateOf<String?>(null) }
    val rawMine = remember(shelf, query) { shelf.matching(query) }
    val rawOthers = remember(shelf, store) {
        val ids = shelf.books.mapTo(HashSet()) { it.id }
        (store as? StoreSearch.Found)?.books.orEmpty().filterNot { it.bookId in ids }
    }
    val hasStore = store != StoreSearch.Off
    val filters = remember(hasStore) {
        if (hasStore) SearchFilter.entries else listOf(SearchFilter.Audiobooks, SearchFilter.All, SearchFilter.Podcasts)
    }
    val activeFilter = if (filter in filters) filter else SearchFilter.Audiobooks
    val mine = remember(rawMine, activeFilter) { rawMine.filter(activeFilter::keepsOwned) }
    val kindFilteredOthers = remember(rawOthers, activeFilter) { rawOthers.filter(activeFilter::keepsStore) }
    val languages = remember(kindFilteredOthers, language) { languagesOf(kindFilteredOthers, language) }
    val activeLanguage = language?.takeIf { it in languages }
    val others = remember(kindFilteredOthers, activeLanguage) {
        if (activeLanguage == null) kindFilteredOthers else kindFilteredOthers.filter { it.language == activeLanguage }
    }
    val showChips = query.isNotBlank() || rawMine.any { it.audible?.podcast == true }
    val list = rememberLazyListState()
    LaunchedEffect(query) {
        language = null
        list.scrollToItem(0)
    }
    LazyColumn(Modifier.fillMaxSize(), list, PaddingValues(top = (edges.top + 14).dp, bottom = edges.bottom.dp)) {
        item { PageHeader("Search", glassBehind, actions::openSettings, refreshing = refreshing) }
        if (showChips) {
            item(key = "filters") {
                Column(Modifier.padding(bottom = 6.dp), Arrangement.spacedBy(8.dp)) {
                    FilterChips(filters, activeFilter, SearchFilter::label) {
                        filter = it
                        language = null
                    }
                    if (languages.size > 1) {
                        FilterChips(listOf(null) + languages, activeLanguage, { it?.let(::languageLabel) ?: "All languages" }) {
                            language = it
                        }
                    }
                }
            }
        }
        if (hasStore && mine.isNotEmpty()) item(key = "mine") { Head("Your books") }
        items(mine, key = { it.id }) { book -> BookRow(book, actions) }
        when (store) {
            StoreSearch.Off -> if (shelf.books.isEmpty()) {
                if (whyEmpty == Emptiness.Loading) item(key = "loading") { Box(Modifier.animateItem()) { SearchSkeleton() } }
                else item(key = "empty") { EmptyShelf(whyEmpty, actions) }
            } else if (mine.isEmpty()) {
                item(key = "none") { Said(emptyMessage(activeFilter, activeLanguage, hiddenByFilter = rawMine.isNotEmpty())) }
            }
            StoreSearch.Looking -> {
                item(key = "store") { Head("On Audible") }
                item(key = "looking") { WorkingArc(LocalPageColors.current.soft, Modifier.padding(horizontal = 20.dp, vertical = 14.dp)) }
            }
            is StoreSearch.Found -> if (others.isNotEmpty()) {
                item(key = "store") { Head("On Audible") }
                items(others, key = { it.bookId }) { book ->
                    CoverRow(book.bookId, book.title, book.authors.joinToString(", "), { actions.open(book) }, note = storeResultNote(book))
                }
            } else if (mine.isEmpty()) {
                val hidden = rawMine.isNotEmpty() || rawOthers.isNotEmpty()
                item(key = "none") { Said(emptyMessage(activeFilter, activeLanguage, hiddenByFilter = hidden)) }
            }
            is StoreSearch.Failed -> {
                item(key = "store") { Head("On Audible") }
                item(key = "failed") { Said(store.problem.inWords()) }
            }
        }
    }
}

private const val NO_MATCH = "No books match. Try a shorter word."

private fun emptyMessage(filter: SearchFilter, language: String?, hiddenByFilter: Boolean): String {
    if (!hiddenByFilter) return NO_MATCH
    if (language != null) return "No ${filter.label.lowercase()} in ${languageLabel(language)}. Try All languages."
    return when (filter) {
        SearchFilter.Audiobooks -> "No audiobooks match. Try All to see podcasts and other audio."
        SearchFilter.Included -> "No Included titles match. Try Audiobooks or All."
        SearchFilter.Podcasts -> "No podcasts match. Try Audiobooks or All."
        SearchFilter.All -> NO_MATCH
    }
}

@Composable
private fun <T> FilterChips(choices: List<T>, chosen: T, name: (T) -> String, onChoose: (T) -> Unit) {
    LazyRow(contentPadding = PaddingValues(horizontal = 20.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        items(choices) { choice ->
            ChoiceButton(name(choice), choice == chosen, side = 20.dp) { onChoose(choice) }
        }
    }
}

@Composable
private fun Head(name: String) =
    Text(name, Type.section, Modifier.padding(start = 20.dp, end = 20.dp, top = 14.dp, bottom = 8.dp).semantics { heading() })

@Composable
private fun Said(words: String) = Text(
    words,
    Type.body,
    Modifier.padding(horizontal = 20.dp, vertical = 14.dp).semantics { liveRegion = LiveRegionMode.Polite },
    LocalPageColors.current.soft,
)
