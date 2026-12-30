package io.github.hkvk.unabridged.ui.bookpage

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import com.kyant.backdrop.backdrops.layerBackdrop
import com.kyant.backdrop.backdrops.rememberLayerBackdrop
import io.github.hkvk.unabridged.R
import io.github.hkvk.unabridged.audible.Problem
import io.github.hkvk.unabridged.theme.LocalPageColors
import io.github.hkvk.unabridged.theme.Type
import io.github.hkvk.unabridged.ui.kit.BookCover
import io.github.hkvk.unabridged.ui.kit.IconButton
import io.github.hkvk.unabridged.ui.kit.LARGE_COVER
import io.github.hkvk.unabridged.ui.kit.Text
import io.github.hkvk.unabridged.ui.kit.TextButton
import io.github.hkvk.unabridged.ui.kit.glassBar
import io.github.hkvk.unabridged.ui.kit.pressable
import io.github.hkvk.unabridged.ui.pages.Ambience
import io.github.hkvk.unabridged.ui.pages.PageEdges
import io.github.hkvk.unabridged.ui.pages.fadeUnderStatusBar

/** What can be done on a book's page. [play] takes the moment to start from, or null to carry on. */
class BookPageActions(
    val back: () -> Unit,
    val more: () -> Unit,
    val play: (Long?) -> Unit,
    val pause: () -> Unit,
    val download: () -> Unit,
    val pauseDownload: () -> Unit,
    val tryAgain: () -> Unit,
    /** Opens the book's page on Audible, for one the listener doesn't have. */
    val buy: () -> Unit,
    val checkBought: () -> Unit,
    /** Finds the other books of an author or a series. */
    val search: (String) -> Unit = {},
    /** Adds an Included (Plus) book straight to the library, falling back to [buy] if ineligible. */
    val addToLibrary: () -> Unit = buy,
)

/** What changes around the book while its page is open. */
@Immutable
data class BookMoment(val playing: Boolean, val gettingReady: Boolean, val online: Boolean, val speed: Float, val buying: Buying = Buying.No)

/** How far the listener is with adding or buying a book of the store. */
enum class Buying { No, Adding, Went, Checking }

/** Why the page has no summary yet. */
sealed interface Missing {
    data object OnItsWay : Missing

    /** [problem] is null when only the connection is missing. */
    data class NotFetched(val problem: Problem?) : Missing
}

@Composable
fun BookPageContent(book: PageBook, moment: BookMoment, missing: Missing?, edges: PageEdges, does: BookPageActions) {
    val listing = book.listing
    val colors = LocalPageColors.current
    val page = colors.page
    val colorsBehind = rememberLayerBackdrop {
        drawRect(page)
        drawContent()
    }
    Box(Modifier.fillMaxWidth().height(300.dp).layerBackdrop(colorsBehind)) {
        Ambience(remember(book.id) { listOf(book.id) }) { 0f }
    }
    var allChapters by rememberSaveable(book.id) { mutableStateOf(false) }
    val current = book.currentChapter()
    val shown = chaptersShown(book.chapters.size, current, allChapters)
    val facts = factsOf(book)
    val summary = remember(book) { summaryParagraphsOf(book) }
    val series = (book.details?.series ?: book.listing?.series).orEmpty().firstOrNull()?.title
    val list = key(book.id) { rememberLazyListState() }
    LazyColumn(
        Modifier.fillMaxSize().fadeUnderStatusBar(edges.top),
        state = list,
        contentPadding = PaddingValues(top = (edges.top + 8).dp, bottom = edges.bottom.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        item(key = "top") {
            Row(Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 4.dp), Arrangement.SpaceBetween) {
                IconButton(R.drawable.ic_arrow_left, "Back", colors.ink, does.back, Modifier.glassBar(colorsBehind, colors), size = 44.dp, iconSize = 21.dp)
                if (listing != null) {
                    IconButton(R.drawable.ic_more, "More", colors.ink, does.more, Modifier.glassBar(colorsBehind, colors), size = 44.dp, iconSize = 21.dp)
                }
            }
        }
        item(key = "head") { Head(book, does.search) }
        item(key = "listen") {
            if (listing == null) NotYours(moment.buying, book.details?.included == true, book.details?.free == true, does)
            else Listen(listing, moment, does)
        }
        if (summary.isNotEmpty() || missing != null) {
            item(key = "summary") { Part { Summary(summary, missing, does.tryAgain) } }
        }
        if (book.chapters.size > 1) {
            item(key = "chapters") { Part { Heading("Chapters") } }
            items(shown.toList(), key = { "chapter $it" }) { index ->
                val chapter = book.chapters[index]
                Line { ChapterRow(chapter, index == current, last = index == shown.last) { does.play(chapter.startMs) } }
            }
            if (allChapters || shown.count() < book.chapters.size) {
                item(key = "all chapters") {
                    Line { TextButton(if (allChapters) "Show fewer" else "All ${book.chapters.size} chapters") { allChapters = !allChapters } }
                }
            }
        }
        if (facts.isNotEmpty()) {
            item(key = "about") {
                Part {
                    Heading("About this book")
                    facts.forEachIndexed { index, (name, value) -> FactRow(name, value, last = index == facts.lastIndex, onClick = series?.takeIf { name == SERIES }?.let { { does.search(it) } }) }
                }
            }
        }
    }
}

@Composable
private fun Head(book: PageBook, onSearch: (String) -> Unit) = Column(
    Modifier.widthIn(max = 560.dp).fillMaxWidth().padding(horizontal = 28.dp),
    horizontalAlignment = Alignment.CenterHorizontally,
) {
    val colors = LocalPageColors.current
    val middle = Type.body.copy(textAlign = TextAlign.Center)
    val shape = RoundedCornerShape(22.dp)
    Box(Modifier.padding(top = 6.dp, bottom = 22.dp).shadow(18.dp, shape, ambientColor = Color(0x99140C20), spotColor = Color(0x99140C20))) {
        BookCover(book.id, 22.dp, Modifier.size(212.dp).semantics { contentDescription = "Cover of ${book.title}" }, px = LARGE_COVER)
    }
    Text(book.title, Type.page.copy(textAlign = TextAlign.Center), Modifier.semantics { heading() })
    book.subtitle?.let { Text(it, middle, Modifier.padding(top = 6.dp), colors.soft) }
    if (book.author.isNotEmpty()) {
        val search = { onSearch(book.author.substringBefore(",").trim()) }
        Box(
            Modifier.padding(top = 2.dp)
                .pressable("Search books by ${book.author}", onClick = search)
                .heightIn(min = 48.dp)
                .padding(horizontal = 12.dp, vertical = 8.dp),
            Alignment.Center,
        ) {
            Text(book.author, middle, Modifier.clearAndSetSemantics {}, color = colors.accent)
        }
    }
    if (book.narrator.isNotEmpty()) Text("Read by ${book.narrator}", middle, color = colors.soft)
}

/** A stretch of the page with room above it. */
@Composable
private fun Part(content: @Composable () -> Unit) = Line(Modifier.padding(top = 30.dp), content)

@Composable
private fun Line(modifier: Modifier = Modifier, content: @Composable () -> Unit) =
    Column(modifier.widthIn(max = 560.dp).fillMaxWidth().padding(horizontal = 20.dp)) { content() }
