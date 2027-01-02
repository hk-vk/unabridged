package io.github.hkvk.unabridged.ui.sheet

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import io.github.hkvk.unabridged.R
import io.github.hkvk.unabridged.book.Filter
import io.github.hkvk.unabridged.book.LibraryView
import io.github.hkvk.unabridged.book.Sort

/** Which books the library shows, in what order and shape. It stays up, as the page behind it changes with each choice. */
@Composable
fun ViewSheet(
    state: SheetState,
    view: LibraryView,
    filters: List<Filter>,
    colors: SheetColors,
    onChange: (LibraryView) -> Unit,
    onBookmarks: () -> Unit,
) = SheetHost(
    state = state,
    title = "Library view",
    colors = colors,
    headerEnd = {
        SegmentedToggle("Grid", "List", view.asList, colors) { onChange(view.copy(asList = it)) }
    },
) {
    Column(Modifier.verticalScroll(rememberScrollState())) {
        GroupHeader(
            name = "Filter",
            colors = colors,
            actionLabel = if (view.isFiltered) "Clear" else null,
            onAction = { onChange(view.clearFilters()) },
        )
        FlowRow(
            Modifier.fillMaxWidth().padding(horizontal = 4.dp),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            filters.forEach { filter ->
                CompactChip(
                    label = filter.label,
                    chosen = filter in view.filters,
                    colors = colors,
                    checkable = true,
                ) { onChange(view.toggle(filter)) }
            }
        }
        GroupName("Sort by", colors)
        FlowRow(
            Modifier.fillMaxWidth().padding(horizontal = 4.dp),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Sort.entries.forEach { sort ->
                CompactChip(
                    label = sort.label,
                    chosen = view.sort == sort,
                    colors = colors,
                    checkable = false,
                ) { onChange(view.copy(sort = sort)) }
            }
        }
        Spacer(Modifier.height(10.dp))
        ActionRow(R.drawable.ic_bookmark, "Bookmarks", null, colors, onBookmarks)
    }
}
