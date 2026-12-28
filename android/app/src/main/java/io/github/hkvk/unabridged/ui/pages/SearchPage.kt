package io.github.hkvk.unabridged.ui.pages

import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import com.kyant.backdrop.Backdrop
import io.github.hkvk.unabridged.book.Shelf
import io.github.hkvk.unabridged.theme.LocalPageColors
import io.github.hkvk.unabridged.theme.Type
import io.github.hkvk.unabridged.ui.BookActions
import io.github.hkvk.unabridged.ui.kit.Text

@Composable
fun SearchPage(
    shelf: Shelf,
    query: String,
    edges: PageEdges,
    glassBehind: Backdrop,
    actions: BookActions,
) {
    val found = shelf.matching(query)
    LazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(top = (edges.top + 14).dp, bottom = edges.bottom.dp)) {
        item { PageHeader("Search", glassBehind, actions::openSettings) }
        items(found, key = { it.id }) { book -> BookRow(book) { actions.open(book) } }
        if (found.isEmpty()) {
            item {
                Text(
                    if (shelf.books.isEmpty()) "Books you add can be found here." else "No books match. Try a shorter word.",
                    Type.body,
                    Modifier.padding(horizontal = 20.dp, vertical = 24.dp),
                    LocalPageColors.current.soft,
                )
            }
        }
    }
}
