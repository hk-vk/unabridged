package io.github.hkvk.unabridged.states

import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.graphics.Color
import io.github.hkvk.unabridged.book.Bookmark
import io.github.hkvk.unabridged.book.Filter
import io.github.hkvk.unabridged.book.LibraryView
import io.github.hkvk.unabridged.book.Place
import io.github.hkvk.unabridged.book.Shelf
import io.github.hkvk.unabridged.theme.BookColors
import io.github.hkvk.unabridged.theme.LocalPageColors
import io.github.hkvk.unabridged.ui.dock.Tab
import io.github.hkvk.unabridged.ui.pages.Emptiness
import io.github.hkvk.unabridged.ui.sheet.AllBookmarksSheet
import io.github.hkvk.unabridged.ui.sheet.BookmarkActions
import io.github.hkvk.unabridged.ui.sheet.BookmarksSheet
import io.github.hkvk.unabridged.ui.sheet.FinishedSheet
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
    "finished" to { Ended() },
    "bookmarks" to { Bookmarked(all = false, madeUpBookmarks { 0 }) },
    "bookmarks-all" to { Bookmarked(all = true, madeUpBookmarks { it }) },
    "bookmarks-none" to { Bookmarked(all = true, emptyList()) },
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
internal fun rememberSheet(sheet: Sheet): SheetState {
    val scope = rememberCoroutineScope()
    return remember { SheetState(scope).apply { show(sheet) } }
}

@Composable
private fun ChoosingView() {
    var view by remember { mutableStateOf(LibraryView()) }
    Library(view)
    ViewSheet(rememberSheet(Sheet.View), view, Filter.entries.filter { it != Filter.All }, LocalPageColors.current.forSheet(), { view = it }) {}
}

@Composable
private fun Ended() {
    Library(LibraryView())
    val done = shelf.books.last()
    FinishedSheet(rememberSheet(Sheet.Finished), done, shelf.upNext(done.id), 1f, null, BookColors.from(Color(0xFF7A3B2E)).forSheet(), {}, {})
}

private val titlesById = shelf.books.associateBy { it.id }

private fun madeUpBookmarks(book: (Int) -> Int) = List(5) { i ->
    Bookmark("made-up-${book(i)}", (i * 47 + 9) * 61_000L, "Chapter ${i * 3 + 1}", addedAt = -i.toLong())
}

/** They can be removed and brought back. */
@Composable
private fun Bookmarked(all: Boolean, bookmarks: List<Bookmark>) {
    var saved by remember { mutableStateOf(bookmarks) }
    val does = BookmarkActions({}, { saved -= it }, { saved += it })
    Library(LibraryView())
    if (all) AllBookmarksSheet(rememberSheet(Sheet.AllBookmarks), saved, titlesById, LocalPageColors.current.forSheet(), does)
    else BookmarksSheet(rememberSheet(Sheet.Bookmarks), saved, BookColors.from(Color(0xFF7A3B2E)).forSheet(), does, {})
}
