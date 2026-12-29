package io.github.hkvk.unabridged.readalong.engine

import kotlin.coroutines.CoroutineContext
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.async
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.launch

/**
 * Does [work], but drops it and returns null as soon as one of [reasons] returns. The work may hold its thread, so the
 * reasons run in [elsewhere].
 */
internal suspend fun <T : Any> givingWay(
    elsewhere: CoroutineContext,
    vararg reasons: suspend () -> Unit,
    work: suspend () -> T,
): T? = coroutineScope {
    val job = async { work() }
    val watches = reasons.map { reason ->
        launch(elsewhere) {
            reason()
            job.cancel()
        }
    }
    try {
        job.await()
    } catch (_: CancellationException) {
        currentCoroutineContext().ensureActive()
        null
    } finally {
        watches.forEach { it.cancel() }
    }
}
