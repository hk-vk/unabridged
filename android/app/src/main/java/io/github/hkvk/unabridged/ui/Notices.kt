package io.github.hkvk.unabridged.ui

import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.ui.Modifier
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.github.hkvk.unabridged.UnabridgedApp
import io.github.hkvk.unabridged.account.inWords
import io.github.hkvk.unabridged.importing.ImportState
import io.github.hkvk.unabridged.playback.NowPlaying
import io.github.hkvk.unabridged.ui.kit.Notice
import io.github.hkvk.unabridged.ui.loading.rememberTakingLong
import kotlinx.coroutines.delay

private const val SHOWN_MS = 6_000L

/** Without a word a first fetch longer than this looks stuck. */
private const val FIRST_FETCH_MS = 3_000L

fun ImportState.inWords(): String? = when (this) {
    is ImportState.Reading -> if (total == 0) "Looking for audio" else "Reading file ${done + 1} of $total"
    is ImportState.Notice -> text
    ImportState.Idle -> null
}

/** What the listener should hear about: books being read, and anything that went wrong. */
@Composable
fun Notices(app: UnabridgedApp, now: NowPlaying?, modifier: Modifier) {
    val importing by app.importer.state.collectAsStateWithLifecycle()
    val accountProblem by app.accountWork.problem.collectAsStateWithLifecycle()
    val fetchProblem by app.accountWork.fetchProblem.collectAsStateWithLifecycle()
    val shelf by app.shelf.collectAsStateWithLifecycle()
    val accountBooks by app.audible.library.books.collectAsStateWithLifecycle()
    val refreshing by app.audible.library.refreshing.collectAsStateWithLifecycle()
    val firstFetch = rememberTakingLong(refreshing && accountBooks == null && fetchProblem == null, FIRST_FETCH_MS)
    // A page without books already says why it couldn't fetch them.
    val saidOnPage = shelf?.books.isNullOrEmpty() && accountProblem == fetchProblem
    val text = importing.inWords() ?: accountProblem?.takeUnless { saidOnPage }?.inWords() ?: now?.problem
        ?: if (firstFetch) "Getting your Audible books. The first time can take a minute." else null
    Notice(text, modifier)
    LaunchedEffect(importing) {
        if (importing is ImportState.Notice) {
            delay(SHOWN_MS)
            app.importer.dismissNotice()
        }
    }
}
