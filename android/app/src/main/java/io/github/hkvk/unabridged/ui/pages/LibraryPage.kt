package io.github.hkvk.unabridged.ui.pages

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.GridItemSpan
import androidx.compose.foundation.lazy.grid.LazyGridState
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.layout.layout
import androidx.compose.ui.unit.dp
import com.kyant.backdrop.Backdrop
import io.github.hkvk.unabridged.book.Shelf
import io.github.hkvk.unabridged.ui.BookActions
import io.github.hkvk.unabridged.ui.loading.LibrarySkeleton

@Composable
fun LibraryPage(
    shelf: Shelf,
    whyEmpty: Emptiness,
    speed: Float,
    edges: PageEdges,
    grid: LazyGridState,
    glassBehind: Backdrop,
    actions: BookActions,
    refreshing: Boolean,
) = LazyVerticalGrid(
    GridCells.Adaptive(130.dp),
    Modifier.fillMaxSize(),
    grid,
    PaddingValues(start = 20.dp, end = 20.dp, top = (edges.top + 14).dp, bottom = edges.bottom.dp),
    horizontalArrangement = Arrangement.spacedBy(14.dp),
    verticalArrangement = Arrangement.spacedBy(18.dp),
) {
    item(key = "header", span = { GridItemSpan(maxLineSpan) }) {
        Box(Modifier.acrossPadding(20)) {
            PageHeader("Library", glassBehind, actions::openSettings, if (shelf.books.isEmpty()) null else actions::addBooks, refreshing)
        }
    }
    if (shelf.books.isEmpty()) {
        if (whyEmpty == Emptiness.Loading) {
            item(key = "loading", span = { GridItemSpan(maxLineSpan) }) { Box(Modifier.animateItem()) { LibrarySkeleton() } }
        } else {
            item(key = "empty", span = { GridItemSpan(maxLineSpan) }) {
                Box(Modifier.animateItem().acrossPadding(20)) { EmptyShelf(whyEmpty, actions) }
            }
        }
    }
    items(shelf.books, key = { it.id }) { book ->
        BookTile(book, progressNote(book, speed), { actions.open(book) }, Modifier.animateItem())
    }
}

/** Reaches over the grid's side padding, for rows that bring their own. */
private fun Modifier.acrossPadding(padding: Int) = layout { measurable, constraints ->
    val extra = padding.dp.roundToPx()
    val placed = measurable.measure(constraints.copy(minWidth = 0, maxWidth = constraints.maxWidth + 2 * extra))
    layout(constraints.maxWidth, placed.height) { placed.place(-extra, 0) }
}
