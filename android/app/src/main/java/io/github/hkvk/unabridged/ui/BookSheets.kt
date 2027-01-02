package io.github.hkvk.unabridged.ui

import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.github.hkvk.unabridged.UnabridgedApp
import io.github.hkvk.unabridged.account.Fetched
import io.github.hkvk.unabridged.audible.BookDetails
import io.github.hkvk.unabridged.book.Listing
import io.github.hkvk.unabridged.ui.dock.Tab
import io.github.hkvk.unabridged.ui.kit.rememberPlayerColors
import io.github.hkvk.unabridged.ui.player.DOCKED
import io.github.hkvk.unabridged.ui.settings.isLogged
import io.github.hkvk.unabridged.ui.sheet.AllBookmarksSheet
import io.github.hkvk.unabridged.ui.sheet.BookSheet
import io.github.hkvk.unabridged.ui.sheet.BookmarkActions
import io.github.hkvk.unabridged.ui.sheet.BookmarksSheet
import io.github.hkvk.unabridged.ui.sheet.FinishedSheet
import io.github.hkvk.unabridged.ui.sheet.Sheet
import io.github.hkvk.unabridged.ui.sheet.SheetColors
import io.github.hkvk.unabridged.ui.sheet.forSheet
import io.github.hkvk.unabridged.ui.sheet.oneBook

/** The bookmarks of the book [bookId], or of every book when it is null. */
@Composable
fun Bookmarks(app: UnabridgedApp, stage: Stage, bookId: String?, colors: SheetColors, actions: BookActions) {
    val saved by app.bookmarks.all.collectAsStateWithLifecycle()
    val shelf by app.shelf.collectAsStateWithLifecycle()
    val episodes by app.episodes.collectAsStateWithLifecycle()
    val books = remember(shelf, episodes) { shelf?.books.orEmpty().associateBy { it.id } + episodes }
    val does = BookmarkActions(
        play = { bookmark ->
            books[bookmark.bookId]?.let { book ->
                actions.play(book, bookmark.positionMs) { plays -> if (plays) stage.showPlayer() else stage.sheet.hide() }
            }
        },
        remove = { bookmark ->
            app.bookmarks.remove(bookmark)
            io.github.hkvk.unabridged.audiobookshelf.parseAbsId(bookmark.bookId)
                ?.takeIf { it.episodeId == null }
                ?.itemId
                ?.let { itemId -> app.abs.deleteBookmark(itemId, bookmark.positionMs) }
        },
        bringBack = { bookmark ->
            app.bookmarks.put(bookmark)
            io.github.hkvk.unabridged.audiobookshelf.parseAbsId(bookmark.bookId)
                ?.takeIf { it.episodeId == null }
                ?.itemId
                ?.let { itemId -> app.abs.createBookmark(itemId, bookmark.positionMs, bookmark.chapter) }
        },
    )
    if (bookId == null) return AllBookmarksSheet(stage.sheet, saved, books, colors, does)
    val absSync by app.settings.absSync.collectAsStateWithLifecycle()
    val (here, elsewhere) = saved.partition { it.bookId == bookId }
    BookmarksSheet(
        stage.sheet,
        here,
        colors,
        does,
        if (elsewhere.isEmpty()) null else ({ stage.sheet.show(Sheet.AllBookmarks) }),
        syncsWithServer = absSync && io.github.hkvk.unabridged.audiobookshelf.parseAbsId(bookId)?.let { it.episodeId == null } == true,
    )
}

@Composable
fun AboutBook(app: UnabridgedApp, stage: Stage, colors: SheetColors, actions: BookActions) {
    val shelf by app.shelf.collectAsStateWithLifecycle()
    val episodes by app.episodes.collectAsStateWithLifecycle()
    val bookId = stage.sheet.about ?: return
    val book = shelf?.books?.find { it.id == bookId } ?: episodes[bookId] ?: return
    val onItsPage = stage.bookPage.isOpen && stage.bookPage.bookId == book.id
    // As it was when the sheet came up, so its row doesn't change while it goes away.
    val hidden = remember(book.id) { app.discord.sharing.value?.choices?.takeIf { it.enabled }?.let { book.id in it.hiddenBooks } }
    val logged = remember(book.id) { if (book.isEpisode) null else isLogged(app.readingLog.state.value, book.id) }
    val continues = remember(book.id) { shelf?.continues(book.id) == true }
    val setAside = remember(book.id) { if (book.isEpisode) null else book.id in app.setAside.all.value.hidden }
    val canSelect = remember(book.id) { stage.atLibrary && !book.isEpisode }
    BookSheet(stage.sheet, book, colors, onItsPage, hasPdf(app, book), hidden, logged, continues, setAside, canSelect, actions)
}

/** Whether a PDF comes with the book. Audible says so a moment after it is asked. */
@Composable
fun hasPdf(app: UnabridgedApp, book: Listing): Boolean {
    val details = remember(book.id) { Fetched<BookDetails>() }
    LaunchedEffect(book.id) { book.audible?.let { details.fetch(app.audible.catalogue.details(it.asin)) } }
    return details.value?.hasPdf == true
}

/** Shows the finished moment once a book has ended and no other sheet is in the way. */
@Composable
fun FollowEnding(app: UnabridgedApp, stage: Stage) {
    val ended by app.playback.ended.collectAsStateWithLifecycle()
    LaunchedEffect(ended, stage.sheet.isUp) {
        val book = ended ?: return@LaunchedEffect
        if (stage.sheet.isUp) return@LaunchedEffect
        stage.sheet.showAbout(book.id, Sheet.Finished)
        app.playback.endSeen()
    }
}

@Composable
fun Finished(app: UnabridgedApp, stage: Stage, actions: BookActions) {
    val shelf by app.shelf.collectAsStateWithLifecycle()
    val episodes by app.episodes.collectAsStateWithLifecycle()
    val speed by app.settings.speed.collectAsStateWithLifecycle()
    val doneId = stage.sheet.about ?: return
    val done = shelf?.books?.find { it.id == doneId } ?: episodes[doneId] ?: return
    // What comes next stays put while the sheet is up, even when one of them starts.
    // For a finished podcast episode, show the next unfinished episodes of that show first.
    val (next, heading) = remember(done.id) {
        val parent = done.parentId
        val nextEpisodes = if (parent != null) {
            val ordered = episodes.values
                .filter { it.parentId == parent }
                .sortedWith(compareBy({ it.publishedAtMs }, { it.releaseDate.orEmpty() }, { it.id }))
            val idx = ordered.indexOfFirst { it.id == done.id }
            val after = if (idx >= 0) ordered.drop(idx + 1) else ordered
            val before = if (idx > 0) ordered.take(idx).asReversed() else emptyList()
            (after + before).filter { it.id != done.id && !it.finished }.take(4)
        } else {
            emptyList()
        }
        if (nextEpisodes.isNotEmpty()) {
            nextEpisodes to (if (done.author.isNotBlank()) "Up next in ${done.author}" else "Up next")
        } else {
            shelf?.upNext(done.id).orEmpty() to "Up next from your library"
        }
    }
    FinishedSheet(
        stage.sheet, done, next, speed, actions.opening, rememberPlayerColors(done).forSheet(),
        onPlay = { book -> actions.play(book) { plays -> if (plays) stage.showPlayer() else stage.sheet.hide() } },
        onLibrary = {
            stage.sheet.hide()
            stage.player.go(DOCKED)
            stage.bookPage.close()
            stage.dock.choose(Tab.Library)
        },
        upNextHeading = heading,
    )
}

/** Asks about books just added that may be one cut up, one folder at a time, once no other sheet is in the way. */
@Composable
fun AskWhetherOneBook(app: UnabridgedApp, stage: Stage) {
    val waiting by app.importer.maybeOne.collectAsStateWithLifecycle()
    LaunchedEffect(waiting, stage.sheet.isUp) {
        val maybe = waiting.firstOrNull() ?: return@LaunchedEffect
        if (stage.sheet.isUp) return@LaunchedEffect
        stage.sheet.ask(oneBook(maybe.folder, maybe.bookIds.size) { app.importer.combine(maybe, app::remove) })
        app.importer.asked(maybe)
    }
}
