package io.github.hkvk.unabridged.states

import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import io.github.hkvk.unabridged.book.Filter
import io.github.hkvk.unabridged.book.LibraryView
import io.github.hkvk.unabridged.book.Place
import io.github.hkvk.unabridged.book.Shelf
import io.github.hkvk.unabridged.theme.LocalPageColors
import io.github.hkvk.unabridged.ui.dock.Tab
import io.github.hkvk.unabridged.ui.pages.Emptiness
import io.github.hkvk.unabridged.ui.sheet.Sheet
import io.github.hkvk.unabridged.ui.sheet.SheetState
import io.github.hkvk.unabridged.ui.sheet.ViewSheet
import io.github.hkvk.unabridged.ui.sheet.forSheet

/** The library's views and the sheets about books. */
val bookStates: Map<String, @Composable () -> Unit> = mapOf(
    "library-list" to { Library(LibraryView(asList = true)) },
    "library-finished" to { Library(LibraryView(filter = Filter.Finished)) },
    "library-none-kept" to { Library(LibraryView(filter = Filter.OnThisPhone)) },
    "library-view" to { ChoosingView() },
)

/** The made-up books, the last two of them finished. */
private val shelf = Shelf(
    madeUpShelf.books.mapIndexed { i, book ->
        if (i < madeUpShelf.books.size - 2) book else book.copy(place = Place(book.lengthMs, updatedAt = 0, finished = true))
    },
)

@Composable
private fun Library(view: LibraryView) = MadeUpPage(Tab.Library, shelf, Emptiness.Loading, view = view)

@Composable
private fun rememberSheet(sheet: Sheet): SheetState {
    val scope = rememberCoroutineScope()
    return remember { SheetState(scope).apply { show(sheet) } }
}

@Composable
private fun ChoosingView() {
    var view by remember { mutableStateOf(LibraryView()) }
    Library(view)
    ViewSheet(rememberSheet(Sheet.View), view, LocalPageColors.current.forSheet()) { view = it }
}
