package io.github.hkvk.unabridged.audible

import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.flow
import kotlinx.serialization.Serializable

/** How long what the store says goes before it is fetched again. */
private const val FRESH_MS = 60 * 60_000L

/** An answer from the store, and when it came. */
@Serializable
internal data class Dated<T>(val at: Long, val value: T)

/** What came from the store, and whether nothing was missing from it. */
internal data class Answer<T>(val value: T, val complete: Boolean = true)

/**
 * The answer in [file], and then a newer one if that is over an hour old. A
 * failure only throws when there was nothing to show. One with something
 * missing isn't kept, and doesn't replace what is there.
 */
internal fun <T> keptAnswer(
    file: SavedJson<Dated<T>>,
    now: () -> Long = System::currentTimeMillis,
    /** Shown when nothing was kept. */
    instead: T? = null,
    fetch: suspend () -> Answer<T>,
): Flow<T> = flow {
    val kept = file.read()
    val shown = kept?.value ?: instead
    if (shown != null) emit(shown)
    if (kept != null && now() - kept.at in 0 until FRESH_MS) return@flow
    val answer = try {
        fetch()
    } catch (error: AudibleException) {
        if (shown == null) throw error
        return@flow
    }
    if (answer.complete) file.write(Dated(now(), answer.value))
    if ((answer.complete || shown == null) && answer.value != shown) emit(answer.value)
}
