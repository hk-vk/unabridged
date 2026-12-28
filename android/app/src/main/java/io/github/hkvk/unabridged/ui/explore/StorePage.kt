package io.github.hkvk.unabridged.ui.explore

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.GridItemSpan
import androidx.compose.foundation.lazy.grid.LazyGridItemSpanScope
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import io.github.hkvk.unabridged.audible.Genre
import io.github.hkvk.unabridged.audible.ReleaseOrder
import io.github.hkvk.unabridged.audible.languageLabel
import io.github.hkvk.unabridged.audible.languagesOf
import io.github.hkvk.unabridged.theme.LocalPageColors
import io.github.hkvk.unabridged.theme.Type
import io.github.hkvk.unabridged.ui.BookActions
import io.github.hkvk.unabridged.ui.kit.Text
import io.github.hkvk.unabridged.ui.kit.pressable
import io.github.hkvk.unabridged.ui.loading.LibrarySkeleton
import io.github.hkvk.unabridged.ui.pages.PageEdges
import io.github.hkvk.unabridged.ui.pages.acrossPadding
import io.github.hkvk.unabridged.ui.settings.SettingsTitle
import java.time.LocalDate

/** A long list of the store's books, with ways to narrow it. */
@Composable
fun StorePage(shelf: StoreShelf, genres: List<Genre>, edges: PageEdges, onBack: () -> Unit, actions: BookActions, mine: Set<String> = emptySet(), onTryAgain: () -> Unit) {
    val all = shelf.books.value
    val choice = shelf.choice
    val shown = remember(all, choice.language) { inLanguage(all.orEmpty(), choice.language) }
    val weeks = remember(shown, choice.order) { if (choice.order == ReleaseOrder.Newest) byWeek(shown, LocalDate.now()) else listOf(null to shown) }
    val wide: LazyGridItemSpanScope.() -> GridItemSpan = { GridItemSpan(maxLineSpan) }
    val problem = shelf.books.problem
    LazyVerticalGrid(
        GridCells.Adaptive(130.dp),
        Modifier.fillMaxSize(),
        shelf.grid,
        PaddingValues(start = 20.dp, end = 20.dp, top = (edges.top + 8).dp, bottom = edges.bottom.dp),
        horizontalArrangement = Arrangement.spacedBy(14.dp),
        verticalArrangement = Arrangement.spacedBy(18.dp),
    ) {
        item(key = "head", span = wide) {
            Column(Modifier.acrossPadding(20), Arrangement.spacedBy(8.dp)) {
                SettingsTitle(shelf.title, onBack)
                if (choice.order != null) {
                    Chips(ReleaseOrder.entries, choice.order, { if (it == ReleaseOrder.Popular) "Popular" else "Newest" }) { shelf.choose(choice.copy(order = it)) }
                    if (genres.isNotEmpty()) {
                        Chips(listOf(null) + genres, choice.genre, { it?.name ?: "All genres" }) { shelf.choose(choice.copy(genre = it)) }
                    }
                }
                if (all != null) {
                    val languages = remember(all, choice.language) { languagesOf(all, choice.language) }
                    if (languages.size > 1) {
                        Chips(listOf(null) + languages, choice.language, { it?.let(::languageLabel) ?: "All languages" }) { shelf.choose(choice.copy(language = it)) }
                    }
                }
            }
        }
        if (all == null) {
            item(key = "nothing", span = wide) {
                if (problem == null) LibrarySkeleton() else Box(Modifier.acrossPadding(20)) { NoStore(problem, actions, onTryAgain) }
            }
        } else if (shown.isEmpty()) {
            item(key = "none", span = wide) {
                Text(
                    "No books here right now. Try another genre or language.",
                    Type.body,
                    Modifier.padding(vertical = 24.dp).semantics { liveRegion = LiveRegionMode.Polite },
                    LocalPageColors.current.soft,
                )
            }
        }
        weeks.forEach { (week, books) ->
            if (week != null) item(key = week, span = wide) { Text(week, Type.section, Modifier.padding(top = 6.dp).semantics { heading() }) }
            items(books, key = { it.asin }) { book -> StoreTile(book, book.asin in mine, actions) }
        }
    }
}

/** One choice out of a few, in a row that scrolls when they don't fit. */
@Composable
private fun <T> Chips(choices: List<T>, chosen: T, name: (T) -> String, onChoose: (T) -> Unit) {
    val colors = LocalPageColors.current
    LazyRow(contentPadding = PaddingValues(horizontal = 20.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        items(choices) { choice ->
            val isChosen = choice == chosen
            Box(
                Modifier.pressable(role = Role.RadioButton) { onChoose(choice) }
                    .semantics { selected = isChosen }
                    .background(if (isChosen) colors.solid else colors.fill, CircleShape)
                    .heightIn(min = 48.dp).padding(horizontal = 18.dp),
                Alignment.Center,
            ) { Text(name(choice), Type.button, color = if (isChosen) colors.onSolid else colors.ink, maxLines = 1) }
        }
    }
}
