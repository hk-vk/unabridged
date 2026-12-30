package io.github.hkvk.unabridged.audible

import io.github.hkvk.unabridged.audible.bridge.MarkSent
import java.util.concurrent.ConcurrentHashMap
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

/** Finished marks made here, kept on the phone until Audible has them. */
internal class MarkSync(
    private val file: SavedJson<Map<String, Boolean>>,
    private val scope: CoroutineScope,
    private val disk: CoroutineDispatcher,
    /** While this is false, marks wait here. */
    private val syncing: () -> Boolean = { true },
    private val send: suspend (asin: String, finished: Boolean) -> MarkSent,
) {
    private val _waiting = MutableStateFlow(file.read().orEmpty())
    private val worker = Worker(scope, ::round)

    /** Marks Audible took without saving them. They wait for the next start instead of going out over and over. */
    private val unsaved: MutableSet<String> = ConcurrentHashMap.newKeySet()

    /** By ASIN. */
    val waiting: Map<String, Boolean> get() = _waiting.value

    fun wake() = worker.wake()

    fun stop() = worker.stop()

    fun set(asin: String, finished: Boolean) {
        unsaved -= asin
        change { it + (asin to finished) }
        wake()
    }

    private suspend fun round() {
        for (asin in waiting.keys - unsaved) {
            if (!syncing()) return
            val finished = waiting[asin] ?: continue
            val sent = try {
                send(asin, finished)
            } catch (error: AudibleException) {
                if (error.problem.stopsSending) return
                continue
            }
            // The listener may have changed their mind meanwhile. That woke the worker again.
            if (waiting[asin] != finished) continue
            if (sent == MarkSent.UNSAVED) unsaved += asin else change { if (it[asin] == finished) it - asin else it }
        }
    }

    private fun change(edit: (Map<String, Boolean>) -> Map<String, Boolean>) {
        _waiting.update(edit)
        scope.launch(disk) { file.write(_waiting.value) }
    }
}
