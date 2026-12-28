package io.github.hkvk.unabridged.readalong.engine

import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.async
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch

/** Waits until nobody [needsPhone], then does [work]. Drops it and returns null as soon as somebody does. */
internal suspend fun <T : Any> givingWay(needsPhone: Flow<Boolean>, work: suspend () -> T): T? {
    needsPhone.first { !it }
    return coroutineScope {
        val job = async { work() }
        // The work may hold its thread, so this watches from another.
        val watch = launch(Dispatchers.Default) {
            needsPhone.first { it }
            job.cancel()
        }
        try {
            job.await()
        } catch (_: CancellationException) {
            currentCoroutineContext().ensureActive()
            null
        } finally {
            watch.cancel()
        }
    }
}
