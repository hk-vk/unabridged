package io.github.hkvk.unabridged.ui.pages

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.foundation.pager.PageSize
import androidx.compose.foundation.pager.PagerState
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import com.kyant.backdrop.Backdrop
import io.github.hkvk.unabridged.book.Book
import io.github.hkvk.unabridged.book.Place
import io.github.hkvk.unabridged.playback.NowPlaying
import io.github.hkvk.unabridged.theme.Type
import io.github.hkvk.unabridged.ui.kit.Text

private const val RECENT = 12

@Composable
fun HomePage(
    shelf: Shelf,
    now: NowPlaying?,
    speed: Float,
    edges: PageEdges,
    list: LazyListState,
    cards: PagerState,
    glassBehind: Backdrop,
    onAccount: () -> Unit,
    onOpen: (Book) -> Unit,
    onPlay: (Book) -> Unit,
    onFiles: () -> Unit,
    onFolder: () -> Unit,
) = LazyColumn(
    Modifier.fillMaxSize(),
    list,
    PaddingValues(top = (edges.top + 14).dp, bottom = edges.bottom.dp),
) {
    item { PageHeader(if (shelf.started) "Continue listening" else "Your books", glassBehind, onAccount) }
    if (shelf.books.isEmpty()) {
        item { EmptyShelf(onFiles, onFolder) }
        return@LazyColumn
    }
    item {
        HorizontalPager(
            cards,
            contentPadding = PaddingValues(start = 20.dp, end = 20.dp, bottom = 34.dp),
            pageSize = PageSize.Fixed(CARD_WIDTH.dp),
            pageSpacing = 12.dp,
            key = { shelf.cards.getOrNull(it)?.id ?: it },
        ) { page ->
            val book = shelf.cards.getOrNull(page) ?: return@HorizontalPager
            BookCard(
                book,
                shelf.places[book.id].start(),
                speed,
                playing = now?.playing == true && now.book.id == book.id,
                offset = { page - (cards.currentPage + cards.currentPageOffsetFraction) },
                onOpen = { onOpen(book) },
                onPlay = { onPlay(book) },
            )
        }
    }
    if (shelf.started) {
        item {
            Text("Added recently", Type.section, Modifier.padding(start = 20.dp, top = 0.dp, bottom = 12.dp).semantics { heading() })
            LazyRow(contentPadding = PaddingValues(horizontal = 20.dp), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                items(shelf.books.take(RECENT), key = { it.id }) { book ->
                    BookTile(book, book.author, { onOpen(book) }, Modifier.width(132.dp))
                }
            }
        }
    }
}

private fun Place?.start(): Long = if (this == null || finished) 0 else positionMs
