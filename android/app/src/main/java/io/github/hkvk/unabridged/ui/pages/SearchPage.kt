package io.github.hkvk.unabridged.ui.pages

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import com.kyant.backdrop.Backdrop
import io.github.hkvk.unabridged.book.Shelf
import io.github.hkvk.unabridged.theme.LocalPageColors
import io.github.hkvk.unabridged.theme.Type
import io.github.hkvk.unabridged.ui.BookActions
import io.github.hkvk.unabridged.ui.kit.Text
import io.github.hkvk.unabridged.ui.loading.SearchSkeleton

@Composable
fun SearchPage(
    shelf: Shelf,
    whyEmpty: Emptiness,
    query: String,
    edges: PageEdges,
    glassBehind: Backdrop,
    actions: BookActions,
    refreshing: Boolean,
) {
    val found = shelf.matching(query)
    LazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(top = (edges.top + 14).dp, bottom = edges.bottom.dp)) {
        item { PageHeader("Search", glassBehind, actions::openSettings, refreshing = refreshing) }
        items(found, key = { it.id }) { book -> BookRow(book, { actions.open(book) }) }
        if (shelf.books.isEmpty()) {
            if (whyEmpty == Emptiness.Loading) item(key = "loading") { Box(Modifier.animateItem()) { SearchSkeleton() } }
            else item(key = "empty") { EmptyShelf(whyEmpty, actions) }
        } else if (found.isEmpty()) {
            item(key = "no match") {
                Text(
                    "No books match. Try a shorter word.",
                    Type.body,
                    Modifier.padding(horizontal = 20.dp, vertical = 24.dp).semantics { liveRegion = LiveRegionMode.Polite },
                    LocalPageColors.current.soft,
                )
            }
        }
    }
}
