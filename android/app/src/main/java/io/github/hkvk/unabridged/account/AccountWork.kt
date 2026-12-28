package io.github.hkvk.unabridged.account

import io.github.hkvk.unabridged.audible.Audible
import io.github.hkvk.unabridged.audible.AudibleException
import io.github.hkvk.unabridged.audible.Problem
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch

private const val SHOWN_MS = 6_000L

/** Runs what the listener asks of their account, and keeps what went wrong until they have seen it. */
class AccountWork(private val audible: Audible, private val scope: CoroutineScope) {
    private val _problem = MutableStateFlow<Problem?>(null)
    val problem: StateFlow<Problem?> = _problem.asStateFlow()

    fun signOut() = run { audible.signOut() }

    /** Looks for new books. Without a connection the known ones still show, so that is nothing to report. */
    fun refresh() = run(quietly = Problem.Offline) { audible.library.refresh() }

    fun removeDownload(asin: String) = run { audible.downloads.delete(asin) }

    private fun run(quietly: Problem? = null, work: suspend () -> Unit) {
        scope.launch {
            try {
                work()
            } catch (error: AudibleException) {
                if (error.problem == quietly) return@launch
                _problem.value = error.problem
                delay(SHOWN_MS)
                _problem.value = null
            }
        }
    }
}
