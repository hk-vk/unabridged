package io.github.hkvk.unabridged.ui.pages

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.GridItemSpan
import androidx.compose.foundation.lazy.grid.LazyGridItemSpanScope
import androidx.compose.foundation.lazy.grid.LazyGridState
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.layout.layout
import androidx.compose.ui.unit.dp
import com.kyant.backdrop.Backdrop
import io.github.hkvk.unabridged.book.Filter
import io.github.hkvk.unabridged.book.LibraryView
import io.github.hkvk.unabridged.book.Shelf
import io.github.hkvk.unabridged.theme.LocalPageColors
import io.github.hkvk.unabridged.theme.Type
import io.github.hkvk.unabridged.ui.BookActions
import io.github.hkvk.unabridged.ui.kit.Text
import io.github.hkvk.unabridged.ui.kit.pressable
import io.github.hkvk.unabridged.ui.loading.LibrarySkeleton

@Composable
fun LibraryPage(
    shelf: Shelf,
    whyEmpty: Emptiness,
    view: LibraryView,
    speed: Float,
    edges: PageEdges,
    grid: LazyGridState,
    glassBehind: Backdrop,
    actions: BookActions,
    refreshing: Boolean,
) {
    val books = remember(shelf, view) { view.of(shelf.books) }
    val wide: LazyGridItemSpanScope.() -> GridItemSpan = { GridItemSpan(maxLineSpan) }
    val hasBooks = shelf.books.isNotEmpty()
    LazyVerticalGrid(
        GridCells.Adaptive(130.dp),
        Modifier.fillMaxSize(),
        grid,
        PaddingValues(start = 20.dp, end = 20.dp, top = (edges.top + 14).dp, bottom = edges.bottom.dp),
        horizontalArrangement = Arrangement.spacedBy(14.dp),
        verticalArrangement = Arrangement.spacedBy(if (view.asList) 0.dp else 18.dp),
    ) {
        item(key = "header", span = wide) {
            Box(Modifier.acrossPadding(20)) {
                PageHeader(
                    "Library", glassBehind, actions::openSettings,
                    if (hasBooks) actions::addBooks else null,
                    if (hasBooks) actions::chooseView else null,
                    filtered = view.filter != Filter.All,
                    refreshing = refreshing,
                )
            }
        }
        if (!hasBooks) {
            if (whyEmpty == Emptiness.Loading) {
                item(key = "loading", span = wide) { Box(Modifier.animateItem()) { LibrarySkeleton() } }
            } else {
                item(key = "empty", span = wide) {
                    Box(Modifier.animateItem().acrossPadding(20)) { EmptyShelf(whyEmpty, actions) }
                }
            }
        } else if (books.isEmpty()) {
            item(key = "none", span = wide) { Box(Modifier.animateItem().acrossPadding(20)) { NothingKept(view.filter, actions) } }
        } else if (view.filter != Filter.All) {
            item(key = "filter", span = wide) { FilterNote(view.filter, books.size, actions::showAllBooks) }
        }
        if (view.asList) {
            items(books, key = { it.id }, span = { wide() }) { book ->
                BookRow(book, { actions.open(book) }, Modifier.animateItem().acrossPadding(20), progressNote(book, speed))
            }
        } else {
            items(books, key = { it.id }) { book ->
                BookTile(book, progressNote(book, speed), { actions.open(book) }, Modifier.animateItem())
            }
        }
    }
}

/** Says that some books are left out, with the way back to all of them. */
@Composable
private fun FilterNote(filter: Filter, count: Int, onShowAll: () -> Unit) = Row(
    Modifier.fillMaxWidth(),
    Arrangement.SpaceBetween,
    Alignment.CenterVertically,
) {
    val colors = LocalPageColors.current
    Text("${filter.label}, $count ${if (count == 1) "book" else "books"}", Type.body, Modifier.weight(1f), colors.soft)
    Box(Modifier.pressable(onClick = onShowAll).heightIn(min = 48.dp), Alignment.Center) { Text("Show all", Type.button, color = colors.accent) }
}

/** Reaches over the grid's side padding, for rows that bring their own. */
private fun Modifier.acrossPadding(padding: Int) = layout { measurable, constraints ->
    val extra = padding.dp.roundToPx()
    val placed = measurable.measure(constraints.copy(minWidth = 0, maxWidth = constraints.maxWidth + 2 * extra))
    layout(constraints.maxWidth, placed.height) { placed.place(-extra, 0) }
}
