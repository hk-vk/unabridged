package io.github.hkvk.unabridged.ui.settings

import android.content.Context
import android.text.format.Formatter
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import io.github.hkvk.unabridged.R
import io.github.hkvk.unabridged.audible.Download
import io.github.hkvk.unabridged.audiobookshelf.AbsDownload
import io.github.hkvk.unabridged.book.Listing
import io.github.hkvk.unabridged.theme.LocalPageColors
import io.github.hkvk.unabridged.theme.Type
import io.github.hkvk.unabridged.ui.kit.BookCover
import io.github.hkvk.unabridged.ui.kit.IconButton
import io.github.hkvk.unabridged.ui.kit.Text
import io.github.hkvk.unabridged.ui.kit.TextButton

/** An Audible book that is whole on this phone. */
data class DownloadedBook(val id: String, val title: String, val bytes: Long)

/** The largest first, as they are looked at to make room. */
fun downloadedBooks(books: List<Listing>): List<DownloadedBook> = books
    .distinctBy { it.id }
    .mapNotNull { book ->
        val audibleBytes = (book.download as? Download.Done)?.bytes
        val absBytes = (book.absDownload as? AbsDownload.Done)?.totalBytes
        val bytes = audibleBytes ?: absBytes ?: return@mapNotNull null
        DownloadedBook(book.id, book.title, bytes)
    }
    .sortedByDescending { it.bytes }

/** "4 books, 1.2 GB", or null when there are none. */
fun summed(books: List<DownloadedBook>, context: Context): String? {
    if (books.isEmpty()) return null
    val count = if (books.size == 1) "1 book" else "${books.size} books"
    return "$count, ${Formatter.formatShortFileSize(context, books.sumOf { it.bytes })}"
}

@Composable
fun DownloadedBooksPage(books: List<DownloadedBook>, onBack: () -> Unit, onRemove: (DownloadedBook) -> Unit, inside: PaddingValues, onRemoveAll: () -> Unit = {}) {
    val context = LocalContext.current
    val soft = LocalPageColors.current.soft
    LazyColumn(Modifier.widthIn(max = 560.dp).fillMaxSize(), contentPadding = inside) {
        item { SettingsTitle("Downloaded books", onBack) }
        item {
            Text(
                summed(books, context) ?: "No downloads yet. Download a book from your library to listen without a connection.",
                Type.body, Modifier.padding(start = 20.dp, end = 20.dp, bottom = 10.dp), soft,
            )
        }
        if (books.size > 1) item { TextButton("Remove all downloads", Modifier.padding(horizontal = 20.dp), onClick = onRemoveAll) }
        items(books, key = { it.id }) { book ->
            Row(
                Modifier.fillMaxWidth().padding(start = 20.dp, end = 8.dp, top = 7.dp, bottom = 7.dp),
                Arrangement.spacedBy(14.dp),
                Alignment.CenterVertically,
            ) {
                BookCover(book.id, 12.dp, Modifier.size(56.dp))
                Column(Modifier.weight(1f)) {
                    Text(book.title, Type.rowTitle, maxLines = 2)
                    Text(Formatter.formatShortFileSize(context, book.bytes), Type.small, color = soft)
                }
                IconButton(R.drawable.ic_delete, "Remove download of ${book.title}", soft, { onRemove(book) }, iconSize = 20.dp)
            }
        }
    }
}
