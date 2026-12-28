package io.github.hkvk.unabridged.audible

import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.MapSerializer
import kotlinx.serialization.builtins.serializer

/** Where a book's download is. A book without one isn't on the phone. */
sealed interface Download {
    /** For its turn, for a network, or for Audible. It starts by itself. */
    data class Waiting(val fraction: Float) : Download

    data class Running(val fraction: Float) : Download

    /** All there, and being made playable. */
    data class Preparing(val fraction: Float) : Download

    /** Until it is started again, which goes on from here. [problem] says why, unless it was asked for. */
    data class Paused(val fraction: Float, val problem: Problem?) : Download

    data class Done(val bytes: Long) : Download
}

/** How often in a row Audible may say it is busy before the listener is told. */
private const val BUSY_TRIES = 5

/** A book asked for and not finished, as it is remembered. */
@Serializable
internal data class Wanted(
    val title: String,
    val totalBytes: Long = 0,
    val problem: Problem? = null,
    val busyTries: Int = 0,
    /** Stays as it was chosen, so a download goes on with the file it began. */
    val quality: SoundQuality = SoundQuality.High,
) {
    /** The book to try again by itself after [problem], or null when that won't help. */
    fun toTryAgain(problem: Problem): Wanted? = when (problem) {
        Problem.Offline -> this
        Problem.Busy -> copy(busyTries = busyTries + 1).takeIf { it.busyTries < BUSY_TRIES }
        else -> null
    }

    /** Where it is when the app starts, with [fetchedBytes] on the phone. */
    fun restored(fetchedBytes: Long, scheduled: Boolean): Download {
        val fraction = if (totalBytes <= 0) 0f else (fetchedBytes.toFloat() / totalBytes).coerceIn(0f, 1f)
        // The listener may have signed in again since.
        return if (scheduled) Download.Waiting(fraction) else Download.Paused(fraction, problem.takeIf { it != Problem.SignedOut })
    }

    companion object {
        val serializer = MapSerializer(String.serializer(), serializer())
    }
}

/** How much was fetched. */
internal fun fractionOf(download: Download?): Float = when (download) {
    is Download.Waiting -> download.fraction
    is Download.Running -> download.fraction
    is Download.Paused -> download.fraction
    is Download.Preparing, is Download.Done -> 1f
    null -> 0f
}
