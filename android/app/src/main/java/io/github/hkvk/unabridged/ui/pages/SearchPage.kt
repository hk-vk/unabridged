package io.github.hkvk.unabridged.ui.pages

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import com.kyant.backdrop.Backdrop
import io.github.hkvk.unabridged.account.bookId
import io.github.hkvk.unabridged.account.inWords
import io.github.hkvk.unabridged.book.Shelf
import io.github.hkvk.unabridged.theme.LocalPageColors
import io.github.hkvk.unabridged.theme.Type
import io.github.hkvk.unabridged.ui.BookActions
import io.github.hkvk.unabridged.ui.kit.Text
import io.github.hkvk.unabridged.ui.loading.SearchSkeleton
import io.github.hkvk.unabridged.ui.loading.WorkingArc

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
    val mine = remember(shelf, query) { shelf.matching(query) }
    val others = remember(shelf, store) {
        val ids = shelf.books.mapTo(HashSet()) { it.id }
        (store as? StoreSearch.Found)?.books.orEmpty().filterNot { it.bookId in ids }
    }
    val list = rememberLazyListState()
    LaunchedEffect(query) { list.scrollToItem(0) }
    LazyColumn(Modifier.fillMaxSize(), list, PaddingValues(top = (edges.top + 14).dp, bottom = edges.bottom.dp)) {
        item { PageHeader("Search", glassBehind, actions::openSettings, refreshing = refreshing) }
        if (store != StoreSearch.Off && mine.isNotEmpty()) item(key = "mine") { Head("Your books") }
        items(mine, key = { it.id }) { book -> BookRow(book, actions) }
        when (store) {
            StoreSearch.Off -> if (shelf.books.isEmpty()) {
                if (whyEmpty == Emptiness.Loading) item(key = "loading") { Box(Modifier.animateItem()) { SearchSkeleton() } }
                else item(key = "empty") { EmptyShelf(whyEmpty, actions) }
            } else if (mine.isEmpty()) {
                item(key = "none") { Said(NO_MATCH) }
            }
            StoreSearch.Looking -> {
                item(key = "store") { Head("On Audible") }
                item(key = "looking") { WorkingArc(LocalPageColors.current.soft, Modifier.padding(horizontal = 20.dp, vertical = 14.dp)) }
            }
            is StoreSearch.Found -> if (others.isNotEmpty()) {
                item(key = "store") { Head("On Audible") }
                items(others, key = { it.bookId }) { book ->
                    CoverRow(book.bookId, book.title, book.authors.joinToString(", "), { actions.open(book) })
                }
            } else if (mine.isEmpty()) {
                item(key = "none") { Said(NO_MATCH) }
            }
            is StoreSearch.Failed -> {
                item(key = "store") { Head("On Audible") }
                item(key = "failed") { Said(store.problem.inWords()) }
            }
        }
    }
}

private const val NO_MATCH = "No books match. Try a shorter word."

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
