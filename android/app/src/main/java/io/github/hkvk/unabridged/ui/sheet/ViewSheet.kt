package io.github.hkvk.unabridged.ui.sheet

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import io.github.hkvk.unabridged.R
import io.github.hkvk.unabridged.book.Filter
import io.github.hkvk.unabridged.book.LibraryView
import io.github.hkvk.unabridged.book.Sort
import io.github.hkvk.unabridged.theme.Type
import io.github.hkvk.unabridged.ui.kit.Text

/** Which books the library shows, in what order and shape. It stays up, as the page behind it changes with each choice. */
@Composable
fun ViewSheet(state: SheetState, view: LibraryView, colors: SheetColors, onChange: (LibraryView) -> Unit, onBookmarks: () -> Unit) = SheetHost(state, "Library view", colors) {
    Column(Modifier.verticalScroll(rememberScrollState())) {
        Group("Show", colors)
        Tiles(Filter.entries.map { it.label }, view.filter.ordinal, colors) { onChange(view.copy(filter = Filter.entries[it])) }
        Group("Sort by", colors)
        Tiles(Sort.entries.map { it.label }, view.sort.ordinal, colors) { onChange(view.copy(sort = Sort.entries[it])) }
        Group("View as", colors)
        Tiles(listOf("Grid", "List"), if (view.asList) 1 else 0, colors) { onChange(view.copy(asList = it == 1)) }
        Spacer(Modifier.height(12.dp))
        ActionRow(R.drawable.ic_bookmark, "Bookmarks", "The moments you saved, from every book", colors, onBookmarks)
    }
}

@Composable
private fun Group(name: String, colors: SheetColors) =
    Text(name, Type.small, Modifier.padding(start = 12.dp, top = 16.dp, bottom = 8.dp).semantics { heading() }, colors.text.copy(alpha = 0.76f))
