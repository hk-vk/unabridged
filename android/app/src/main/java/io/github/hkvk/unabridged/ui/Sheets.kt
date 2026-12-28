package io.github.hkvk.unabridged.ui

import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.github.hkvk.unabridged.UnabridgedApp
import io.github.hkvk.unabridged.book.Filter
import io.github.hkvk.unabridged.playback.NowPlaying
import io.github.hkvk.unabridged.theme.LocalPageColors
import io.github.hkvk.unabridged.ui.kit.rememberBookColors
import io.github.hkvk.unabridged.ui.player.DOCKED
import io.github.hkvk.unabridged.ui.player.PlayHead
import io.github.hkvk.unabridged.ui.player.READING
import io.github.hkvk.unabridged.ui.readalong.LanguageSheet
import io.github.hkvk.unabridged.ui.readalong.ReadingBook
import io.github.hkvk.unabridged.ui.readalong.ReadingSheet
import io.github.hkvk.unabridged.ui.sheet.AddBooksSheet
import io.github.hkvk.unabridged.ui.sheet.AskWhichPlace
import io.github.hkvk.unabridged.ui.sheet.ChaptersSheet
import io.github.hkvk.unabridged.ui.sheet.LiveUpdatesOffSheet
import io.github.hkvk.unabridged.ui.sheet.MoreSheet
import io.github.hkvk.unabridged.ui.sheet.PlaceSheet
import io.github.hkvk.unabridged.ui.sheet.QualitySheet
import io.github.hkvk.unabridged.ui.sheet.RemoveAllDownloadsSheet
import io.github.hkvk.unabridged.ui.sheet.RemoveDownloadSheet
import io.github.hkvk.unabridged.ui.sheet.Sheet
import io.github.hkvk.unabridged.ui.sheet.SignOutSheet
import io.github.hkvk.unabridged.ui.sheet.SleepSheet
import io.github.hkvk.unabridged.ui.sheet.SpeedSheet
import io.github.hkvk.unabridged.ui.sheet.SupportSheet
import io.github.hkvk.unabridged.ui.sheet.ViewSheet
import io.github.hkvk.unabridged.ui.sheet.forSheet

/** The sheet that is up, if any. */
@Composable
fun Sheets(app: UnabridgedApp, stage: Stage, now: NowPlaying?, head: PlayHead, actions: BookActions) {
    val state = stage.sheet
    val onTimerStarted = rememberTimerAlertAccess(app, state)
    AskWhichPlace(state, app.audible.listening, app.playback, now?.book)
    if (!state.visible) return
    val pageColors = LocalPageColors.current.forSheet()
    when (state.sheet) {
        Sheet.AddBooks -> return AddBooksSheet(state, pageColors, actions.chooseFiles, actions.chooseFolder)
        Sheet.View -> {
            val view by app.settings.libraryView.collectAsStateWithLifecycle()
            // Few libraries have podcasts, so the others aren't asked about them.
            val filters = remember { Filter.entries.filter { it != Filter.Podcasts || it == view.filter || app.shelf.value?.books.orEmpty().any(it::keeps) } }
            return ViewSheet(state, view, filters, pageColors, app.settings::setLibraryView) { state.show(Sheet.AllBookmarks) }
        }
        Sheet.Finished -> return Finished(app, stage, actions)
        Sheet.AllBookmarks -> {
            val colors = if (now != null && stage.player.stage != DOCKED) rememberBookColors(now.book).forSheet() else pageColors
            return Bookmarks(app, stage, null, colors, actions)
        }
        // From the settings it is about no book in particular.
        Sheet.Reading -> if (stage.settings.isOpen) return ReadingSheet(state, app.readAlong.choices, null, pageColors)
        Sheet.Quality -> {
            val quality by app.downloadChoices.quality.collectAsStateWithLifecycle()
            return QualitySheet(state, quality, pageColors, app.downloadChoices::setQuality)
        }
        Sheet.RemoveDownload -> {
            val book = remember(state.about) { app.shelf.value?.books?.find { it.id == state.about } } ?: return
            return RemoveDownloadSheet(state, book.title, pageColors) { actions.removeDownload(book) }
        }
        Sheet.RemoveAllDownloads -> return RemoveAllDownloadsSheet(state, pageColors, actions::removeAllDownloads)
        Sheet.Support -> return SupportSheet(state, pageColors)
        Sheet.SignOut -> return SignOutSheet(state, pageColors, app.accountWork::signOut)
        Sheet.Book -> return AboutBook(app, stage, pageColors, actions)
        Sheet.BookmarksOf -> return Bookmarks(app, stage, state.about, pageColors, actions)
        else -> Unit
    }
    val playing = now ?: return
    val colors = rememberBookColors(playing.book).forSheet()
    val playback = app.playback
    when (state.sheet) {
        Sheet.Chapters -> {
            val speed by app.settings.speed.collectAsStateWithLifecycle()
            ChaptersSheet(state, playing, head, speed, colors) { playback.jumpTo(it.startMs) }
        }
        Sheet.Reading -> {
            val search = {
                state.hide()
                stage.player.searching = true
            }
            ReadingSheet(state, app.readAlong.choices, ReadingBook(playing.book.id, search) { state.show(Sheet.Language) }, colors)
        }
        Sheet.Language -> LanguageSheet(state, app.readAlong.choices, playing.book.id, colors)
        Sheet.Place -> PlaceSheet(state, playback, app.audible.listening, playing.book, colors)
        Sheet.Speed -> SpeedSheet(state, playback, colors)
        Sheet.Sleep -> SleepSheet(state, playback, colors, onTimerStarted)
        Sheet.LiveUpdatesOff -> LiveUpdatesOffSheet(state, colors, app.liveUpdates::openSettings)
        Sheet.Bookmarks -> Bookmarks(app, stage, playing.book.id, colors, actions)
        Sheet.More -> MoreSheet(
            state, playing.book, colors, actions.isDownload(playing.book),
            onReadAlong = if (stage.player.last < READING) null else ({
                state.hide()
                stage.player.go(READING)
            }),
            onAddBookmark = {
                app.bookmarks.add(playing.book, playback.positionMs)
                state.show(Sheet.Bookmarks)
            },
            isFinished = remember { actions.isFinished(playing.book) },
            onFinished = { finished ->
                actions.markFinished(playing.book.id, playing.book.durationMs, finished)
                if (finished) stage.player.go(DOCKED)
            },
            onRemoved = if (actions.isStreamed(playing.book)) null else ({
                stage.player.go(DOCKED)
                actions.remove(playing.book)
            }),
        )
        else -> Unit
    }
}
