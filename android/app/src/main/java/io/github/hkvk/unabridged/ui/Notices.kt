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
import kotlinx.coroutines.delay

private const val SHOWN_MS = 6_000L

/** What the listener should hear about: books being read, and anything that went wrong. */
@Composable
fun Notices(app: UnabridgedApp, now: NowPlaying?, modifier: Modifier) {
    val importing by app.importer.state.collectAsStateWithLifecycle()
    val accountProblem by app.accountWork.problem.collectAsStateWithLifecycle()
    val text = when (val state = importing) {
        is ImportState.Reading -> if (state.total == 0) "Looking for audio" else "Reading file ${state.done + 1} of ${state.total}"
        is ImportState.Notice -> state.text
        ImportState.Idle -> accountProblem?.inWords() ?: now?.problem
    }
    Notice(text, modifier)
    LaunchedEffect(importing) {
        if (importing is ImportState.Notice) {
            delay(SHOWN_MS)
            app.importer.dismissNotice()
        }
    }
}
