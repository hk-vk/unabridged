package io.github.hkvk.unabridged.ui.explore

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.foundation.pager.rememberPagerState
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import com.kyant.backdrop.Backdrop
import io.github.hkvk.unabridged.account.bookId
import io.github.hkvk.unabridged.account.inWords
import io.github.hkvk.unabridged.audible.BookDetails
import io.github.hkvk.unabridged.audible.Explore
import io.github.hkvk.unabridged.audible.Genre
import io.github.hkvk.unabridged.audible.Problem
import io.github.hkvk.unabridged.audible.ReleaseOrder
import io.github.hkvk.unabridged.theme.LocalPageColors
import io.github.hkvk.unabridged.theme.Type
import io.github.hkvk.unabridged.ui.BookActions
import io.github.hkvk.unabridged.ui.kit.Text
import io.github.hkvk.unabridged.ui.kit.pressable
import io.github.hkvk.unabridged.ui.loading.ExploreSkeleton
import io.github.hkvk.unabridged.ui.pages.CoverTile
import io.github.hkvk.unabridged.ui.pages.Explained
import io.github.hkvk.unabridged.ui.pages.PageEdges
import io.github.hkvk.unabridged.ui.pages.PageHeader
import io.github.hkvk.unabridged.ui.pages.SolidButton

/** The store's front page: a pick, what is new, what is popular, and the genres. */
@Composable
fun ExploreFront(
    store: Explore?,
    problem: Problem?,
    state: ExploreState,
    edges: PageEdges,
    glassBehind: Backdrop,
    actions: BookActions,
    /** The ASINs of the books the listener has. */
    mine: Set<String> = emptySet(),
    onTryAgain: () -> Unit,
) {
    val genreColumns = if (LocalDensity.current.fontScale > 1.4f) 1 else 2
    LazyColumn(Modifier.fillMaxSize(), state.list, PaddingValues(top = (edges.top + 14).dp, bottom = edges.bottom.dp)) {
        item(key = "header") { PageHeader("Explore", glassBehind, actions::openSettings) }
        if (store == null) {
            item(key = "nothing") { if (problem == null) ExploreSkeleton() else NoStore(problem, actions, onTryAgain) }
            return@LazyColumn
        }
        if (store.picks.isNotEmpty()) {
            item(key = "picks") {
                HorizontalPager(rememberPagerState { store.picks.size }, contentPadding = PaddingValues(horizontal = 20.dp), pageSpacing = 12.dp) { page ->
                    PickCard(store.picks[page]) { actions.open(it) }
                }
            }
        }
        shelf("New releases", store.newReleases, mine, actions) { state.seeReleases(ReleaseOrder.Newest) }
        shelf("Popular now", store.popular, mine, actions) { state.seeReleases(ReleaseOrder.Popular) }
        shelf("Bestsellers", store.bestSellers, mine, actions)
        if (store.genres.isEmpty()) return@LazyColumn
        item(key = "genres") { ShelfHead("Browse by genre") }
        items(store.genres.chunked(genreColumns), key = { it.first().id }) { row ->
            Row(Modifier.padding(horizontal = 20.dp), Arrangement.spacedBy(20.dp)) {
                row.forEach { genre -> GenreButton(genre, Modifier.weight(1f)) { state.seeGenre(genre) } }
                repeat(genreColumns - row.size) { Spacer(Modifier.weight(1f)) }
            }
        }
    }
}

private fun LazyListScope.shelf(title: String, books: List<BookDetails>, mine: Set<String>, actions: BookActions, onSeeAll: (() -> Unit)? = null) {
    if (books.isEmpty()) return
    item(key = title) {
        Column {
            ShelfHead(title, onSeeAll)
            LazyRow(contentPadding = PaddingValues(horizontal = 20.dp), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                items(books, key = { it.asin }) { book -> StoreTile(book, book.asin in mine, actions, Modifier.width(132.dp)) }
            }
        }
    }
}

/** A book of the store. One the listener has already offers what their own books do. */
@Composable
fun StoreTile(book: BookDetails, isMine: Boolean, actions: BookActions, modifier: Modifier = Modifier) = CoverTile(
    book.bookId, book.title, if (isMine) "In your library" else book.authors.joinToString(", "), { actions.open(book) }, modifier, onLongClick = { actions.showMore(book) },
)

@Composable
private fun ShelfHead(title: String, onSeeAll: (() -> Unit)? = null) = Row(
    Modifier.fillMaxWidth().padding(start = 20.dp, end = 8.dp, top = 24.dp).heightIn(min = 48.dp),
    Arrangement.SpaceBetween,
    Alignment.CenterVertically,
) {
    Text(title, Type.section, Modifier.weight(1f).semantics { heading() })
    if (onSeeAll != null) {
        Box(Modifier.pressable("See all, $title", onClick = onSeeAll).heightIn(min = 48.dp).padding(horizontal = 12.dp), Alignment.Center) {
            Text("See all", Type.button, color = LocalPageColors.current.accent)
        }
    }
}

@Composable
private fun GenreButton(genre: Genre, modifier: Modifier, onClick: () -> Unit) {
    val line = LocalPageColors.current.hairline
    Box(
        modifier.pressable(onClick = onClick)
            .drawBehind { drawLine(line, Offset(0f, size.height), Offset(size.width, size.height), 1.dp.toPx()) }
            .heightIn(min = 52.dp).padding(vertical = 8.dp),
        Alignment.CenterStart,
    ) { Text(genre.name, Type.button, maxLines = 2) }
}

/** Why the store isn't here, and the way to it. */
@Composable
fun NoStore(problem: Problem, actions: BookActions, onTryAgain: () -> Unit) {
    if (problem == Problem.SignedOut) {
        Explained("Sign in to explore", "New releases, popular books and genres come from your Audible account.") {
            SolidButton("Sign in to Audible", actions::signIn)
        }
    } else {
        Explained("Explore isn’t here yet", problem.inWords()) { SolidButton("Try again", onTryAgain) }
    }
}
