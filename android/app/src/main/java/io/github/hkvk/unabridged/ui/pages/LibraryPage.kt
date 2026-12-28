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
import io.github.hkvk.unabridged.book.Book

@Composable
fun LibraryPage(
    shelf: Shelf,
    speed: Float,
    edges: PageEdges,
    grid: LazyGridState,
    glassBehind: Backdrop,
    onAccount: () -> Unit,
    onAdd: () -> Unit,
    onOpen: (Book) -> Unit,
    onFiles: () -> Unit,
    onFolder: () -> Unit,
) = LazyVerticalGrid(
    GridCells.Adaptive(130.dp),
    Modifier.fillMaxSize(),
    grid,
    PaddingValues(start = 20.dp, end = 20.dp, top = (edges.top + 14).dp, bottom = edges.bottom.dp),
    horizontalArrangement = Arrangement.spacedBy(14.dp),
    verticalArrangement = Arrangement.spacedBy(18.dp),
) {
    item(span = { GridItemSpan(maxLineSpan) }) {
        Box(Modifier.acrossPadding(20)) { PageHeader("Library", glassBehind, onAccount, onAdd.takeIf { shelf.books.isNotEmpty() }) }
    }
    if (shelf.books.isEmpty()) {
        item(span = { GridItemSpan(maxLineSpan) }) { Box(Modifier.acrossPadding(20)) { EmptyShelf(onFiles, onFolder) } }
    }
    items(shelf.books, key = { it.id }) { book ->
        BookTile(book, progressNote(book, shelf.places[book.id], speed), { onOpen(book) })
    }
}

/** Reaches over the grid's side padding, for rows that bring their own. */
private fun Modifier.acrossPadding(padding: Int) = layout { measurable, constraints ->
    val extra = padding.dp.roundToPx()
    val placed = measurable.measure(constraints.copy(minWidth = 0, maxWidth = constraints.maxWidth + 2 * extra))
    layout(constraints.maxWidth, placed.height) { placed.place(-extra, 0) }
}
