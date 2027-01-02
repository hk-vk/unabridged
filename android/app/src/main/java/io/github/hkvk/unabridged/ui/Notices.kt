package io.github.hkvk.unabridged.ui

import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalAccessibilityManager
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.github.hkvk.unabridged.UnabridgedApp
import io.github.hkvk.unabridged.account.inWords
import io.github.hkvk.unabridged.importing.ImportState
import io.github.hkvk.unabridged.playback.NowPlaying
import io.github.hkvk.unabridged.ui.kit.Notice
import io.github.hkvk.unabridged.ui.kit.NoticeAction
import io.github.hkvk.unabridged.ui.loading.rememberTakingLong
import io.github.hkvk.unabridged.ui.settings.TrackerLogo
import io.github.hkvk.unabridged.ui.settings.title
import kotlinx.coroutines.delay

private const val SHOWN_MS = 6_000L

/** Long enough to read it and get to Undo. */
private const val UNDO_MS = 10_000L

/** Without a word a first fetch longer than this looks stuck. */
private const val FIRST_FETCH_MS = 3_000L

fun ImportState.inWords(): String? = when (this) {
    is ImportState.Reading -> if (total == 0) "Looking for audio" else "Reading file ${done + 1} of $total"
    is ImportState.Notice -> text
    ImportState.Idle -> null
}

/** What the listener should hear about: books being read, and anything that went wrong. */
@Composable
fun Notices(app: UnabridgedApp, now: NowPlaying?, actions: BookActions, modifier: Modifier) {
    val importing by app.importer.state.collectAsStateWithLifecycle()
    val accountProblem by app.accountWork.problem.collectAsStateWithLifecycle()
    val fetchProblem by app.accountWork.fetchProblem.collectAsStateWithLifecycle()
    val shelf by app.shelf.collectAsStateWithLifecycle()
    val accountBooks by app.audible.library.books.collectAsStateWithLifecycle()
    val refreshing by app.audible.library.refreshing.collectAsStateWithLifecycle()
    val firstFetch = rememberTakingLong(refreshing && accountBooks == null && fetchProblem == null, FIRST_FETCH_MS)
    // A page without books already says why it couldn't fetch them.
    val saidOnPage = shelf?.books.isNullOrEmpty() && accountProblem == fetchProblem
    val refused by app.audible.listening.refused.collectAsStateWithLifecycle()
    val notTaken = refused?.let { asin -> app.audible.library.find(asin) }
        ?.let { "Audible didn’t take your place in ${it.title}. It’s kept on this phone." }
    val absNotice by app.abs.notice.collectAsStateWithLifecycle()
    val connected by app.readingLog.connected.collectAsStateWithLifecycle()
    val text = connected?.let { "Connected to ${it.title}" } ?: importing.inWords() ?: absNotice ?: accountProblem?.takeUnless { saidOnPage }?.inWords() ?: now?.problem ?: notTaken
        ?: if (firstFetch) "Getting your Audible books. The first time can take a minute." else null
    val undoable = actions.undoable
    Notice(
        undoable?.text ?: text,
        modifier,
        if (undoable == null) connected?.let { { TrackerLogo(it) } } else null,
        undoable?.let { NoticeAction("Undo", actions::undo) },
    )
    val accessibility = LocalAccessibilityManager.current
    LaunchedEffect(undoable) {
        if (undoable == null) return@LaunchedEffect
        delay(accessibility?.calculateRecommendedTimeoutMillis(UNDO_MS, containsControls = true) ?: UNDO_MS)
        actions.undoSeen()
    }
    LaunchedEffect(connected) {
        if (connected == null) return@LaunchedEffect
        delay(SHOWN_MS)
        app.readingLog.connectedSeen()
    }
    LaunchedEffect(absNotice) {
        if (absNotice == null) return@LaunchedEffect
        delay(SHOWN_MS)
        app.abs.clearNotice()
    }
    LaunchedEffect(refused) {
        if (refused == null) return@LaunchedEffect
        delay(SHOWN_MS)
        app.audible.listening.refusalSeen()
    }
    LaunchedEffect(importing) {
        if (importing is ImportState.Notice) {
            // A line for each reason, and each takes time to read.
            delay(SHOWN_MS * (importing.inWords().orEmpty().count { it == '\n' } + 1))
            app.importer.dismissNotice()
        }
    }
}
