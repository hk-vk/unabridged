package io.github.hkvk.unabridged.ui.pages

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import com.kyant.backdrop.Backdrop
import io.github.hkvk.unabridged.R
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
import io.github.hkvk.unabridged.ui.kit.Icon
import io.github.hkvk.unabridged.ui.kit.Text
import io.github.hkvk.unabridged.ui.kit.pressable
import io.github.hkvk.unabridged.ui.loading.SearchSkeleton
import io.github.hkvk.unabridged.ui.loading.WorkingArc

/** Which kinds of audio Search shows. Defaults to regular audiobooks so podcasts and shows stay out of the way. */
enum class SearchFilter(val label: String) {
    Audiobooks("Audiobooks"),
    All("All"),
    Included("Included"),
    Podcasts("Podcasts");

    fun keepsOwned(book: Listing): Boolean = when (this) {
        Audiobooks -> book.audible?.podcast != true && book.absBook?.podcast != true
        All -> true
        Included -> false
        Podcasts -> book.audible?.podcast == true || book.absBook?.podcast == true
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
        if (book.free) add("Free")
        else if (book.included) add("Included")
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
    sourceLabel: String? = null,
    showSourceBadges: Boolean = false,
) {
    var filter by remember { mutableStateOf(SearchFilter.Audiobooks) }
    var language by remember(query) { mutableStateOf<String?>(null) }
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
    val kindFilteredOthers = remember(rawOthers, activeFilter) { filterStoreResults(rawOthers, activeFilter, null) }
    val languages = remember(kindFilteredOthers) { languagesOf(kindFilteredOthers, null) }
    val activeLanguage = language?.takeIf { it in languages }
    val others = remember(rawOthers, activeFilter, activeLanguage) { filterStoreResults(rawOthers, activeFilter, activeLanguage) }
    // Keep chips visible whenever a non-default filter is active so the user can never get trapped.
    val showChips = activeFilter != SearchFilter.Audiobooks || rawOthers.isNotEmpty() || rawMine.any { it.audible?.podcast == true || it.absBook?.podcast == true }
    var choosesLanguage by remember(query) { mutableStateOf(false) }
    val list = rememberLazyListState()
    LaunchedEffect(query) { list.scrollToItem(0) }
    LazyColumn(Modifier.fillMaxSize(), list, PaddingValues(top = (edges.top + 14).dp, bottom = edges.bottom.dp)) {
        item { PageHeader("Search", glassBehind, actions::openSourceSwitcher, refreshing = refreshing, subtitle = sourceLabel) }
        if (showChips) {
            item(key = "filters") {
                SmallChoices(filters, activeFilter, SearchFilter::label) {
                    filter = it
                    language = null
                }
            }
        }
        if (hasStore && mine.isNotEmpty()) item(key = "mine") { Head("Your books") }
        items(mine, key = { it.id }) { book -> BookRow(book, actions, showSource = showSourceBadges) }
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
                item(key = "store") {
                    Head("On Audible") {
                        Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
                            if (store.looking) WorkingArc(LocalPageColors.current.soft)
                            if (languages.size > 1) LanguageButton(activeLanguage, choosesLanguage) { choosesLanguage = !choosesLanguage }
                        }
                    }
                }
                if (choosesLanguage && languages.size > 1) {
                    item(key = "languages") {
                        SmallChoices(listOf(null) + languages, activeLanguage, { it?.let(::languageLabel) ?: "All" }) { language = it }
                    }
                }
                items(others, key = { it.bookId }) { book ->
                    CoverRow(book.bookId, book.title, book.authors.joinToString(", "), { actions.open(book) }, note = storeResultNote(book))
                }
            } else if (store.looking) {
                item(key = "store") { Head("On Audible") }
                item(key = "looking") { WorkingArc(LocalPageColors.current.soft, Modifier.padding(horizontal = 20.dp, vertical = 14.dp)) }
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

/** Choices small enough to stay out of the books' way. Each still takes a whole finger. */
@Composable
private fun <T> SmallChoices(choices: List<T>, chosen: T, name: (T) -> String, onChoose: (T) -> Unit) {
    val colors = LocalPageColors.current
    LazyRow(contentPadding = PaddingValues(horizontal = 10.dp)) {
        items(choices) { choice ->
            val isChosen = choice == chosen
            Box(
                Modifier.pressable(role = Role.RadioButton) { onChoose(choice) }.semantics { selected = isChosen }.widthIn(min = 48.dp).height(48.dp),
                Alignment.Center,
            ) {
                Text(
                    name(choice),
                    Type.small.copy(fontWeight = if (isChosen) FontWeight.SemiBold else FontWeight.Medium),
                    Modifier.background(if (isChosen) colors.fill else Color.Transparent, CircleShape).padding(horizontal = 11.dp, vertical = 6.dp),
                    if (isChosen) colors.accent else colors.soft,
                    maxLines = 1,
                )
            }
        }
    }
}

/** Says which language the store's books are in, and opens the others. */
@Composable
private fun LanguageButton(language: String?, open: Boolean, onClick: () -> Unit) {
    val colors = LocalPageColors.current
    Row(
        Modifier.pressable(onClick = onClick).height(48.dp).padding(horizontal = 4.dp),
        Arrangement.spacedBy(4.dp),
        Alignment.CenterVertically,
    ) {
        Text(language?.let(::languageLabel) ?: "All languages", Type.small, color = if (language == null) colors.soft else colors.accent, maxLines = 1)
        Icon(R.drawable.ic_chevron_down, colors.soft, 16.dp, Modifier.rotate(if (open) 180f else 0f))
    }
}

@Composable
private fun Head(name: String, end: @Composable () -> Unit = {}) = Row(
    Modifier.fillMaxWidth().heightIn(min = 48.dp).padding(start = 20.dp, end = 16.dp, top = 4.dp),
    Arrangement.SpaceBetween,
    Alignment.CenterVertically,
) {
    Text(name, Type.section, Modifier.semantics { heading() })
    end()
}

@Composable
private fun Said(words: String) = Text(
    words,
    Type.body,
    Modifier.padding(horizontal = 20.dp, vertical = 14.dp).semantics { liveRegion = LiveRegionMode.Polite },
    LocalPageColors.current.soft,
)
