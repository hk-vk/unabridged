package io.github.hkvk.unabridged.ui.pages

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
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
import io.github.hkvk.unabridged.book.Shelf
import io.github.hkvk.unabridged.playback.NowPlaying
import io.github.hkvk.unabridged.theme.Type
import io.github.hkvk.unabridged.ui.BookActions
import io.github.hkvk.unabridged.ui.kit.Text
import io.github.hkvk.unabridged.ui.loading.HomeSkeleton

private const val RECENT = 12

@Composable
fun HomePage(
    shelf: Shelf,
    whyEmpty: Emptiness,
    now: NowPlaying?,
    speed: Float,
    edges: PageEdges,
    list: LazyListState,
    cards: PagerState,
    glassBehind: Backdrop,
    actions: BookActions,
    refreshing: Boolean,
    sourceLabel: String? = null,
    showSourceBadges: Boolean = false,
) = LazyColumn(
    Modifier.fillMaxSize(),
    list,
    PaddingValues(top = (edges.top + 14).dp, bottom = edges.bottom.dp),
) {
    item(key = "header") {
        PageHeader("Home", glassBehind, actions::openSourceSwitcher, refreshing = refreshing, subtitle = sourceLabel)
    }
    if (shelf.books.isEmpty()) {
        if (whyEmpty == Emptiness.Loading) item(key = "loading") { Box(Modifier.animateItem()) { HomeSkeleton() } }
        else item(key = "empty") { Box(Modifier.animateItem()) { EmptyShelf(whyEmpty, actions) } }
        return@LazyColumn
    }
    if (shelf.shown.isEmpty()) {
        item(key = "hidden") { Box(Modifier.animateItem()) { AllHidden(actions) } }
        return@LazyColumn
    }
    item(key = "cards") {
        Column(Modifier.animateItem()) {
            SectionName(if (shelf.started) "Continue listening" else "Your books")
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
                    speed,
                    playing = now?.playing == true && now.book.id == book.id,
                    offset = { page - (cards.currentPage + cards.currentPageOffsetFraction) },
                    actions,
                )
            }
        }
    }
    if (shelf.started) {
        item(key = "recent") {
            Column(Modifier.animateItem()) {
                SectionName("Added recently")
                LazyRow(contentPadding = PaddingValues(horizontal = 20.dp), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                    items(shelf.shown.take(RECENT), key = { it.id }) { book ->
                        BookTile(book, book.author, actions, Modifier.width(132.dp), showSourceBadge = showSourceBadges)
                    }
                }
            }
        }
    }
}

@Composable
private fun SectionName(name: String) = Text(name, Type.section, Modifier.padding(start = 20.dp, bottom = 12.dp).semantics { heading() })
