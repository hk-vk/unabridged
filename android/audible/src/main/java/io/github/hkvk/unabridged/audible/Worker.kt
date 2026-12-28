package io.github.hkvk.unabridged.audible

import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.launch

/** Does [work] each time it is woken, once at a time. Woken while at it, it goes round once more. */
internal class Worker(scope: CoroutineScope, private val work: suspend () -> Unit) {
    private val wakes = Channel<Unit>(Channel.CONFLATED)
    private val job = scope.launch { for (wake in wakes) work() }

    fun wake() {
        wakes.trySend(Unit)
    }

    fun stop() = job.cancel()
}

/** Whether nothing else will get through to Audible either, until something changes. */
internal val Problem.stopsSending: Boolean
    get() = this == Problem.Offline || this == Problem.Busy || this == Problem.SignedOut
