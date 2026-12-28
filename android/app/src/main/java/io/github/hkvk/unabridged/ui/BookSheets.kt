package io.github.hkvk.unabridged.ui

import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.github.hkvk.unabridged.UnabridgedApp
import io.github.hkvk.unabridged.ui.sheet.AllBookmarksSheet
import io.github.hkvk.unabridged.ui.sheet.BookmarkActions
import io.github.hkvk.unabridged.ui.sheet.BookmarksSheet
import io.github.hkvk.unabridged.ui.sheet.Sheet
import io.github.hkvk.unabridged.ui.sheet.SheetColors

/** The bookmarks of the book [bookId], or of every book when it is null. */
@Composable
fun Bookmarks(app: UnabridgedApp, stage: Stage, bookId: String?, colors: SheetColors, actions: BookActions) {
    val saved by app.bookmarks.all.collectAsStateWithLifecycle()
    val shelf by app.shelf.collectAsStateWithLifecycle()
    val books = remember(shelf) { shelf?.books.orEmpty().associateBy { it.id } }
    val does = BookmarkActions(
        play = { bookmark ->
            books[bookmark.bookId]?.let { book ->
                actions.play(book, bookmark.positionMs) { plays -> if (plays) stage.showPlayer() else stage.sheet.hide() }
            }
        },
        remove = app.bookmarks::remove,
        bringBack = app.bookmarks::put,
    )
    if (bookId == null) return AllBookmarksSheet(stage.sheet, saved, books, colors, does)
    val (here, elsewhere) = saved.partition { it.bookId == bookId }
    BookmarksSheet(stage.sheet, here, colors, does, if (elsewhere.isEmpty()) null else ({ stage.sheet.show(Sheet.AllBookmarks) }))
}
