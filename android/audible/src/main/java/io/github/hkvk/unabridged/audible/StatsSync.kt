package io.github.hkvk.unabridged.audible

import io.github.hkvk.unabridged.audible.bridge.ListeningSpan
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.serialization.Serializable

/** Ignore accidental tap-play-pause blips shorter than this. */
private const val MIN_SPAN_MS = 5_000L

/** Bound on-disk backlog when offline for a long time. */
private const val MAX_QUEUED_SPANS = 200

@Serializable
internal data class PendingListening(
    val asin: String,
    val startAtMs: Long,
    val endAtMs: Long,
    val startPositionMs: Long,
    val endPositionMs: Long,
    val lengthMs: Long,
    val timezone: String,
    val streaming: Boolean,
    val online: Boolean,
    val speed: Float,
) {
    fun toBridge() = ListeningSpan(
        asin = asin,
        startAtMs = startAtMs,
        endAtMs = endAtMs,
        startPositionMs = startPositionMs.coerceAtLeast(0L).toULong(),
        endPositionMs = endPositionMs.coerceAtLeast(0L).toULong(),
        lengthMs = lengthMs.coerceAtLeast(0L).toULong(),
        timezone = timezone,
        streaming = streaming,
        online = online,
        speed = speed,
    )
}

/**
 * Queues completed listening segments on disk and flushes them to Audible's
 * `/1.0/stats/events` endpoint so both online and offline listening count
 * toward Audible daily listening minutes and streaks.
 */
internal class StatsSync(
    private val file: SavedJson<List<PendingListening>>,
    private val scope: CoroutineScope,
    private val disk: CoroutineDispatcher,
    /** While this is false, listening isn't recorded, so it can't be counted later either. */
    private val syncing: () -> Boolean = { true },
    private val send: suspend (List<ListeningSpan>) -> Unit,
) {
    private val _waiting = MutableStateFlow(file.read().orEmpty())
    private val worker = Worker(scope, ::round)

    val waiting: List<PendingListening> get() = _waiting.value

    fun wake() = worker.wake()

    fun stop() = worker.stop()

    fun record(span: PendingListening) {
        if (!syncing() || span.endAtMs - span.startAtMs < MIN_SPAN_MS) return
        change { (it + span).takeLast(MAX_QUEUED_SPANS) }
        wake()
    }

    private suspend fun round() {
        if (!syncing()) return
        val batch = waiting
        if (batch.isEmpty()) return
        try {
            send(batch.map(PendingListening::toBridge))
        } catch (error: AudibleException) {
            if (error.problem.stopsSending) return
            // Permanent 4xx rejection on this batch: drop it so future listening isn't wedged.
        }
        change { current ->
            val sent = batch.size
            if (current.size >= sent && current.subList(0, sent) == batch) current.drop(sent) else current - batch.toSet()
        }
    }

    private fun change(edit: (List<PendingListening>) -> List<PendingListening>) {
        _waiting.update(edit)
        scope.launch(disk) { file.write(_waiting.value) }
    }
}
