package io.github.hkvk.unabridged.ui

import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.github.hkvk.unabridged.UnabridgedApp
import io.github.hkvk.unabridged.book.BookSource
import io.github.hkvk.unabridged.book.Filter
import io.github.hkvk.unabridged.book.chapterIndexAt
import io.github.hkvk.unabridged.playback.NowPlaying
import io.github.hkvk.unabridged.readalong.ReadAlongState
import io.github.hkvk.unabridged.theme.LocalPageColors
import io.github.hkvk.unabridged.ui.kit.rememberPlayerColors
import io.github.hkvk.unabridged.ui.player.DOCKED
import io.github.hkvk.unabridged.ui.player.PlayHead
import io.github.hkvk.unabridged.ui.player.READING
import io.github.hkvk.unabridged.ui.readalong.LanguageSheet
import io.github.hkvk.unabridged.ui.readalong.ReadingBook
import io.github.hkvk.unabridged.ui.readalong.ReadingSheet
import io.github.hkvk.unabridged.ui.settings.isLogged
import io.github.hkvk.unabridged.ui.sheet.AddBooksSheet
import io.github.hkvk.unabridged.ui.sheet.AskWhichPlace
import io.github.hkvk.unabridged.ui.sheet.ChaptersSheet
import io.github.hkvk.unabridged.ui.sheet.DiscordSheet
import io.github.hkvk.unabridged.ui.sheet.EpisodesSheet
import io.github.hkvk.unabridged.ui.sheet.LiveUpdatesOffSheet
import io.github.hkvk.unabridged.ui.sheet.MoreSheet
import io.github.hkvk.unabridged.ui.sheet.PlaceSheet
import io.github.hkvk.unabridged.ui.sheet.QualitySheet
import io.github.hkvk.unabridged.ui.sheet.QuestionSheet
import io.github.hkvk.unabridged.ui.sheet.Sheet
import io.github.hkvk.unabridged.ui.sheet.SleepSheet
import io.github.hkvk.unabridged.ui.sheet.SourceSheet
import io.github.hkvk.unabridged.ui.sheet.SpeedSheet
import io.github.hkvk.unabridged.ui.sheet.SupportSheet
import io.github.hkvk.unabridged.ui.sheet.UpdateSheet
import io.github.hkvk.unabridged.ui.sheet.ViewSheet
import io.github.hkvk.unabridged.ui.sheet.forSheet

/** The sheet that is up, if any. */
@Composable
fun Sheets(app: UnabridgedApp, stage: Stage, now: NowPlaying?, head: PlayHead, actions: BookActions) {
    val state = stage.sheet
    val onTimerStarted = rememberTimerAlertAccess(app, state)
    AskWhichPlace(state, app.audible.listening, app.absBooks, app.playback, now?.book)
    if (!state.visible) return
    val pageColors = LocalPageColors.current.forSheet()
    when (state.sheet) {
        Sheet.AddBooks -> return AddBooksSheet(state, pageColors, actions.chooseFiles, actions.chooseFolder)
        Sheet.Source -> {
            val selected by app.settings.sourceFilter.collectAsStateWithLifecycle()
            val audibleAccount by app.audible.account.collectAsStateWithLifecycle()
            val absAccount by app.abs.account.collectAsStateWithLifecycle()
            val shelf by app.shelf.collectAsStateWithLifecycle()
            val counts = remember(shelf) {
                shelf?.shown.orEmpty().groupingBy { it.source }.eachCount()
            }
            return SourceSheet(
                state = state,
                selectedSource = selected,
                audibleAccount = audibleAccount,
                absAccount = absAccount,
                counts = counts,
                colors = pageColors,
                onSelect = app.settings::setSourceFilter,
                onConnectAbs = actions::connectAbs,
                onOpenSettings = actions::openSettings,
            )
        }
        Sheet.View -> {
            val view by app.settings.libraryView.collectAsStateWithLifecycle()
            val sourceFilter by app.settings.sourceFilter.collectAsStateWithLifecycle()
            val shelf by app.shelf.collectAsStateWithLifecycle()
            val visible = remember(shelf, sourceFilter) { shelf?.fromSource(sourceFilter) }
            val visibleBooks = visible?.books.orEmpty()
            val anyHidden = visible?.hidden.orEmpty().isNotEmpty()
            val hasRemote = visibleBooks.any { it.source != BookSource.Local }
            val hasLocal = visibleBooks.any { it.source == BookSource.Local }
            val filters = remember(visible, view.filters) {
                Filter.entries.filter { filter ->
                    when (filter) {
                        Filter.All -> false
                        Filter.Podcasts -> filter in view.filters || visibleBooks.any(filter::keeps)
                        Filter.Downloaded -> filter in view.filters || (hasRemote && !hasLocal)
                        Filter.OnThisPhone -> filter in view.filters || (hasRemote && hasLocal)
                        Filter.NotDownloaded -> filter in view.filters || hasRemote
                        Filter.YourFiles -> filter in view.filters || (hasRemote && hasLocal)
                        Filter.Hidden -> filter in view.filters || anyHidden
                        else -> true
                    }
                }
            }
            return ViewSheet(state, view, filters, pageColors, app.settings::setLibraryView) { state.show(Sheet.AllBookmarks) }
        }
        Sheet.Finished -> return Finished(app, stage, actions)
        Sheet.AllBookmarks -> {
            val colors = if (now != null && stage.player.stage != DOCKED) rememberPlayerColors(now.book).forSheet() else pageColors
            return Bookmarks(app, stage, null, colors, actions)
        }
        // From the settings it is about no book in particular.
        Sheet.Reading -> if (stage.settings.isOpen) return ReadingSheet(state, app.readAlong.choices, null, pageColors)
        Sheet.Quality -> {
            val quality by app.downloadChoices.quality.collectAsStateWithLifecycle()
            return QualitySheet(state, quality, pageColors, app.downloadChoices::setQuality)
        }
        Sheet.Question -> {
            val colors = if (now != null && stage.player.stage != DOCKED && !stage.settings.isOpen) rememberPlayerColors(now.book).forSheet() else pageColors
            return QuestionSheet(state, state.question ?: return, colors)
        }
        Sheet.Support -> return SupportSheet(state, pageColors)
        Sheet.Update -> return UpdateSheet(state, app.updates, pageColors)
        Sheet.Discord -> {
            val sharing by app.discord.sharing.collectAsStateWithLifecycle()
            val speed by app.settings.speed.collectAsStateWithLifecycle()
            val (choices, status) = sharing ?: return
            val listening = remember(now?.book?.id, now?.chapterIndex, now?.playing, speed) { now?.let { app.listening(it, speed) } }
            return DiscordSheet(state, listening, choices, status.user, pageColors, app.discord::choose, app.discord::disconnect)
        }
        Sheet.Book -> return AboutBook(app, stage, pageColors, actions)
        Sheet.BookmarksOf -> return Bookmarks(app, stage, state.about, pageColors, actions)
        else -> Unit
    }
    val playing = now ?: return
    val colors = rememberPlayerColors(playing.book).forSheet()
    val playback = app.playback
    when (state.sheet) {
        Sheet.Chapters -> {
            val speed by app.settings.speed.collectAsStateWithLifecycle()
            val episodes by app.episodes.collectAsStateWithLifecycle()
            val currentEp = episodes[playing.book.id]
            val siblings = remember(currentEp?.parentId, episodes) {
                val parent = currentEp?.parentId ?: return@remember emptyList()
                episodes.values
                    .filter { it.parentId == parent }
                    .sortedWith(compareBy({ it.publishedAtMs }, { it.releaseDate.orEmpty() }, { it.id }))
            }
            if (currentEp != null && playing.book.chapters.size <= 1 && siblings.size > 1) {
                EpisodesSheet(state, playing, siblings, colors) { actions.play(it) }
            } else {
                ChaptersSheet(state, playing, head, speed, colors) { playback.jumpTo(it.startMs) }
            }
        }
        Sheet.Reading -> {
            val readAlongState by app.readAlong.state.collectAsStateWithLifecycle()
            val wholeBookIds by app.readAlong.wholeBookIds.collectAsStateWithLifecycle()
            val canTranscribe = readAlongState is ReadAlongState.Reading
            val streamed = actions.isStreamed(playing.book)
            ReadingSheet(
                state,
                app.readAlong.choices,
                ReadingBook(
                    id = playing.book.id,
                    title = playing.book.title,
                    allTranscribed = app.readAlong.isWholeBookTranscribed(playing.book, readAlongState),
                    isStreamed = streamed,
                    wholeBookActive = playing.book.id in wholeBookIds && !streamed,
                    onRetranscribeChapter = if (canTranscribe) app.readAlong::retranscribeChapter else null,
                    onTranscribeWholeBook = if (canTranscribe && !streamed) app.readAlong::transcribeWholeBook else null,
                    onStopWholeBook = if (canTranscribe && !streamed) ({ app.readAlong.stopWholeBook(playing.book.id) }) else null,
                    onLanguage = { state.show(Sheet.Language) },
                ),
                colors,
            )
        }
        Sheet.Language -> LanguageSheet(state, app.readAlong.choices, playing.book.id, colors)
        Sheet.Place -> PlaceSheet(state, playback, app.audible.listening, app.absBooks, playing.book, colors)
        Sheet.Speed -> SpeedSheet(state, playback, colors)
        Sheet.Sleep -> SleepSheet(state, playback, colors, onTimerStarted)
        Sheet.LiveUpdatesOff -> LiveUpdatesOffSheet(state, colors, app.liveUpdates::openSettings)
        Sheet.Bookmarks -> Bookmarks(app, stage, playing.book.id, colors, actions)
        Sheet.More -> {
            val shelf by app.shelf.collectAsStateWithLifecycle()
            val episodes by app.episodes.collectAsStateWithLifecycle()
            val listing = shelf?.books?.find { it.id == playing.book.id } ?: episodes[playing.book.id]
            MoreSheet(
                state, playing.book, colors, actions.isDownload(playing.book),
                onReadAlong = if (stage.player.last < READING) null else ({
                    state.hide()
                    stage.player.go(READING)
                }),
                onAddBookmark = {
                    val posMs = playback.positionMs
                    app.bookmarks.add(playing.book, posMs)
                    io.github.hkvk.unabridged.audiobookshelf.parseAbsId(playing.book.id)
                        ?.takeIf { it.episodeId == null }
                        ?.itemId
                        ?.let { itemId ->
                            val chapter = playing.book.chapters[playing.book.chapterIndexAt(posMs)].title
                            app.abs.createBookmark(itemId, posMs, chapter)
                        }
                    state.show(Sheet.Bookmarks)
                },
                onPdf = listing?.takeIf { hasPdf(app, it) }?.let { book -> { state.hide(); actions.openPdf(book) } },
                isFinished = listing?.finished == true,
                onFinished = { finished ->
                    actions.markFinished(playing.book.id, finished)
                },
                isLogged = remember(playing.book.id) { if (listing?.isEpisode == true) null else isLogged(app.readingLog.state.value, playing.book.id) },
                onLogged = { actions.log(playing.book.id, it) },
                onRemove = if (actions.isStreamed(playing.book)) null else ({ actions.askToRemove(playing.book.id) }),
            )
        }
        else -> Unit
    }
}
