package io.github.hkvk.unabridged.ui.pages

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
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
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.layout
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.zIndex
import com.kyant.backdrop.Backdrop
import io.github.hkvk.unabridged.R
import io.github.hkvk.unabridged.book.Filter
import io.github.hkvk.unabridged.book.LibraryView
import io.github.hkvk.unabridged.book.Listing
import io.github.hkvk.unabridged.book.Shelf
import io.github.hkvk.unabridged.book.primarySeries
import io.github.hkvk.unabridged.theme.LocalPageColors
import io.github.hkvk.unabridged.theme.Type
import io.github.hkvk.unabridged.ui.BookActions
import io.github.hkvk.unabridged.ui.Selecting
import io.github.hkvk.unabridged.ui.SelectingHeader
import io.github.hkvk.unabridged.ui.kit.Icon
import io.github.hkvk.unabridged.ui.kit.Text
import io.github.hkvk.unabridged.ui.kit.TextButton
import io.github.hkvk.unabridged.ui.kit.pressable
import io.github.hkvk.unabridged.ui.kit.silentWhen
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
    selecting: Selecting,
    refreshing: Boolean,
    sourceLabel: String? = null,
    absOfflineHost: String? = null,
    showSourceBadges: Boolean = false,
) {
    val sections = remember(shelf, view) { view.sections(view.from(shelf)) }
    val totalCount = remember(sections) { sections.sumOf { it.books.size } }
    val wide: LazyGridItemSpanScope.() -> GridItemSpan = { GridItemSpan(maxLineSpan) }
    val hasBooks = shelf.books.isNotEmpty()
    val hidden = Filter.Hidden in view.filters
    if (selecting.on) {
        val shown = remember(sections) { sections.flatMap { it.books } }
        SelectingHeader(selecting, shown, glassBehind, Modifier.padding(top = (edges.top + 14).dp).zIndex(1f))
    }
    LazyVerticalGrid(
        GridCells.Adaptive(130.dp),
        Modifier.fillMaxSize(),
        grid,
        PaddingValues(start = 20.dp, end = 20.dp, top = (edges.top + 14).dp, bottom = edges.bottom.dp),
        horizontalArrangement = Arrangement.spacedBy(14.dp),
        verticalArrangement = Arrangement.spacedBy(if (view.asList) 0.dp else 18.dp),
    ) {
        item(key = "header", span = wide) {
            Box(Modifier.acrossPadding(20).silentWhen(selecting.on).graphicsLayer { alpha = if (selecting.on) 0f else 1f }) {
                PageHeader(
                    "Library", glassBehind, actions::openSourceSwitcher,
                    if (hasBooks) actions::addBooks else null,
                    if (hasBooks) actions::chooseView else null,
                    filtered = view.isFiltered,
                    refreshing = refreshing,
                    subtitle = sourceLabel,
                )
            }
        }
        if (absOfflineHost != null) {
            item(key = "abs-offline", span = wide) {
                val colors = LocalPageColors.current
                Column(
                    Modifier
                        .fillMaxWidth()
                        .background(colors.fill, RoundedCornerShape(18.dp))
                        .padding(horizontal = 16.dp, vertical = 14.dp),
                    verticalArrangement = Arrangement.spacedBy(4.dp),
                ) {
                    Text("Can’t reach $absOfflineHost", Type.body, color = colors.ink)
                    Text("Books you downloaded still play. The rest come back when the server does.", Type.caption, color = colors.soft)
                    TextButton("Try again", onClick = actions::lookForBooks)
                }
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
        } else {
            if (view.isFiltered && (totalCount > 0 || view.activeFilters.size > 1)) {
                item(key = "filter", span = wide) {
                    ActiveFilterBar(view.activeFilters, totalCount, actions::removeFilter)
                }
            }
            if (totalCount == 0) {
                item(key = "none", span = wide) { Box(Modifier.animateItem().acrossPadding(20)) { NothingKept(view.activeFilters, actions) } }
            }
        }
        sections.forEachIndexed { index, section ->
            val heading = section.title
            if (heading != null) {
                item(key = if (section.isSeries) "series:$heading" else "standalone", span = wide) {
                    SeriesSectionHeader(heading, section.books.size, first = index == 0, asList = view.asList)
                }
            }
            if (view.asList) {
                items(section.books, key = { it.id }, span = { wide() }) { book ->
                    Row(Modifier.animateItem().acrossPadding(20), verticalAlignment = Alignment.CenterVertically) {
                        BookRow(book, actions, Modifier.weight(1f), libraryNote(book, speed, section.isSeries), showSource = showSourceBadges, selecting)
                        if (hidden) ShowAgain(book, actions, Modifier.padding(end = 20.dp))
                    }
                }
            } else {
                items(section.books, key = { it.id }) { book ->
                    Column(Modifier.animateItem(), Arrangement.spacedBy(8.dp)) {
                        BookTile(book, libraryNote(book, speed, section.isSeries), actions, showSourceBadge = showSourceBadges, selecting = selecting)
                        if (hidden) ShowAgain(book, actions, Modifier.fillMaxWidth())
                    }
                }
            }
        }
        if (!hidden && shelf.hidden.isNotEmpty() && shelf.shown.isNotEmpty()) {
            item(key = "hidden", span = wide) { HiddenBooks(shelf.hidden.size, Modifier.animateItem(), actions::showHidden) }
        }
    }
}

@Composable
private fun ShowAgain(book: Listing, actions: BookActions, modifier: Modifier) {
    val colors = LocalPageColors.current
    Box(
        modifier
            .pressable("Show ${book.title} again") { actions.showAgain(book) }
            .heightIn(min = 48.dp)
            .background(colors.fill, CircleShape)
            .padding(horizontal = 16.dp),
        Alignment.Center,
    ) {
        Text("Show again", Type.caption.copy(fontWeight = FontWeight.Medium), color = colors.ink, maxLines = 1)
    }
}

/** At the end of the library, the way to the books hidden from it. */
@Composable
private fun HiddenBooks(count: Int, modifier: Modifier, onSee: () -> Unit) = Box(modifier.fillMaxWidth(), Alignment.Center) {
    val colors = LocalPageColors.current
    val books = if (count == 1) "1 hidden book" else "$count hidden books"
    Row(
        Modifier.pressable("See $books", onClick = onSee).heightIn(min = 48.dp).padding(horizontal = 16.dp),
        Arrangement.spacedBy(8.dp),
        Alignment.CenterVertically,
    ) {
        Text(books, Type.body, color = colors.soft)
        Text("See", Type.button, color = colors.accent)
    }
}

private fun libraryNote(book: Listing, speed: Float, showSeriesNumber: Boolean): String {
    val base = progressNote(book, speed)
    if (!showSeriesNumber) return base
    val num = primarySeries(book)?.number?.trim()?.takeIf(String::isNotEmpty) ?: return base
    val label = if (num.startsWith("book ", ignoreCase = true)) num else "Book $num"
    return "$label · $base"
}

@Composable
private fun SeriesSectionHeader(title: String, count: Int, first: Boolean, asList: Boolean) = Row(
    Modifier
        .fillMaxWidth()
        .padding(top = if (first) 4.dp else 14.dp, bottom = if (asList) 6.dp else 0.dp)
        .semantics { heading() },
    Arrangement.spacedBy(12.dp),
    Alignment.CenterVertically,
) {
    val colors = LocalPageColors.current
    Text(title, Type.section, Modifier.weight(1f), colors.ink, maxLines = 1)
    Text(if (count == 1) "1 book" else "$count books", Type.caption, color = colors.soft, maxLines = 1)
}

/** Shows each active filter as a dismissible pill beside the matching count. */
@Composable
private fun ActiveFilterBar(filters: List<Filter>, count: Int, onRemove: (Filter) -> Unit) = Row(
    Modifier.fillMaxWidth(),
    Arrangement.spacedBy(10.dp),
    Alignment.CenterVertically,
) {
    val colors = LocalPageColors.current
    FlowRow(
        Modifier.weight(1f),
        horizontalArrangement = Arrangement.spacedBy(8.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        filters.forEach { filter ->
            Row(
                Modifier
                    .pressable("Remove ${filter.label} filter") { onRemove(filter) }
                    .heightIn(min = 34.dp)
                    .background(colors.fill, CircleShape)
                    .padding(start = 12.dp, end = 9.dp, top = 6.dp, bottom = 6.dp),
                Arrangement.spacedBy(6.dp),
                Alignment.CenterVertically,
            ) {
                Text(filter.label, Type.caption.copy(fontWeight = FontWeight.Medium), color = colors.ink, maxLines = 1)
                Icon(R.drawable.ic_cancel, colors.soft, 12.dp)
            }
        }
    }
    Text("$count ${if (count == 1) "book" else "books"}", Type.caption, color = colors.soft, maxLines = 1)
}

/** Reaches over the grid's side padding, for rows that bring their own. */
fun Modifier.acrossPadding(padding: Int) = layout { measurable, constraints ->
    val extra = padding.dp.roundToPx()
    val placed = measurable.measure(constraints.copy(minWidth = 0, maxWidth = constraints.maxWidth + 2 * extra))
    layout(constraints.maxWidth, placed.height) { placed.place(-extra, 0) }
}
