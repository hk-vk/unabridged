package io.github.hkvk.unabridged.ui.sheet

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.runtime.Composable
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import io.github.hkvk.unabridged.R
import io.github.hkvk.unabridged.book.Bookmark
import io.github.hkvk.unabridged.book.Listing
import io.github.hkvk.unabridged.book.clockTime
import io.github.hkvk.unabridged.theme.Type
import io.github.hkvk.unabridged.ui.kit.BookCover
import io.github.hkvk.unabridged.ui.kit.IconButton
import io.github.hkvk.unabridged.ui.kit.Text
import io.github.hkvk.unabridged.ui.kit.TextButton
import io.github.hkvk.unabridged.ui.kit.pressable

/** What the bookmark sheets can do with a bookmark. */
class BookmarkActions(val play: (Bookmark) -> Unit, val remove: (Bookmark) -> Unit, val bringBack: (Bookmark) -> Unit)

/** One book's bookmarks, in the order of the book. */
@Composable
fun BookmarksSheet(
    state: SheetState,
    bookmarks: List<Bookmark>,
    colors: SheetColors,
    actions: BookmarkActions,
    /** Null when no other book has any. */
    onAll: (() -> Unit)?,
    syncsWithServer: Boolean = false,
) = BookmarkList(state, "Bookmarks", bookmarks, compareBy { it.positionMs }, colors, actions, onAll, syncsWithServer) { bookmark ->
    Column {
        Text(bookmark.chapter, Type.row, color = colors.text, maxLines = 2)
        Text(clockTime(bookmark.positionMs), Type.time, color = colors.text.copy(alpha = 0.72f))
    }
}

/** Every book's bookmarks, newest first. [books] has the books they are in. */
@Composable
fun AllBookmarksSheet(state: SheetState, bookmarks: List<Bookmark>, books: Map<String, Listing>, colors: SheetColors, actions: BookmarkActions) =
    BookmarkList(state, "All bookmarks", bookmarks.filter { it.bookId in books }, compareByDescending { it.addedAt }, colors, actions, null) { bookmark ->
        val title = books.getValue(bookmark.bookId).title
        BookCover(bookmark.bookId, 10.dp, Modifier.size(48.dp))
        Column {
            Text(title, Type.rowTitle, color = colors.text, maxLines = 1)
            val place = listOf(clockTime(bookmark.positionMs), bookmark.chapter).filter { it != title }.joinToString(", ")
            Text(place, Type.small.copy(fontFeatureSettings = "tnum"), color = colors.text.copy(alpha = 0.72f), maxLines = 1)
        }
    }

/** A removed bookmark leaves a way back in its place for as long as the sheet is up. */
@Composable
private fun BookmarkList(
    state: SheetState,
    title: String,
    saved: List<Bookmark>,
    order: Comparator<Bookmark>,
    colors: SheetColors,
    actions: BookmarkActions,
    onAll: (() -> Unit)?,
    syncsWithServer: Boolean = false,
    about: @Composable (Bookmark) -> Unit,
) = SheetHost(state, title, colors) {
    val removed = remember { mutableStateListOf<Bookmark>() }
    val rows = (saved + (removed - saved.toSet())).sortedWith(order)
    if (rows.isEmpty()) {
        Column(Modifier.padding(horizontal = 12.dp, vertical = 8.dp), Arrangement.spacedBy(8.dp)) {
            Text("No bookmarks yet", Type.section, color = colors.text)
            Text(
                if (syncsWithServer) "Save a moment from the player and find it here. Bookmarks sync with your Audiobookshelf server."
                else "Save a moment from the player and find it here. Bookmarks are stored on this phone.",
                Type.body,
                color = colors.text.copy(alpha = 0.76f),
            )
        }
    }
    LazyColumn {
        items(rows) { bookmark ->
            if (bookmark in saved) {
                BookmarkRow(bookmark, colors, { actions.play(bookmark) }, about) {
                    removed += bookmark
                    actions.remove(bookmark)
                }
            } else {
                RemovedRow(colors) { actions.bringBack(bookmark) }
            }
        }
        if (onAll != null) item { ActionRow(R.drawable.ic_bookmark, "All bookmarks", null, colors, onAll) }
    }
}

@Composable
private fun BookmarkRow(bookmark: Bookmark, colors: SheetColors, onPlay: () -> Unit, about: @Composable (Bookmark) -> Unit, onRemove: () -> Unit) =
    Row(Modifier.fillMaxWidth().heightIn(min = 64.dp), verticalAlignment = Alignment.CenterVertically) {
        Row(
            Modifier.weight(1f).pressable(pressedScale = 0.98f, onClick = onPlay).heightIn(min = 64.dp).padding(horizontal = 12.dp, vertical = 8.dp),
            Arrangement.spacedBy(14.dp),
            Alignment.CenterVertically,
        ) { about(bookmark) }
        IconButton(R.drawable.ic_delete, "Remove bookmark at ${clockTime(bookmark.positionMs)}", colors.text.copy(alpha = 0.72f), onRemove, iconSize = 20.dp)
    }

@Composable
private fun RemovedRow(colors: SheetColors, onUndo: () -> Unit) =
    Row(Modifier.fillMaxWidth().heightIn(min = 64.dp).padding(horizontal = 12.dp), Arrangement.SpaceBetween, Alignment.CenterVertically) {
        Text("Bookmark removed", Type.row, color = colors.text.copy(alpha = 0.72f))
        TextButton("Undo", color = colors.text, onClick = onUndo)
    }
