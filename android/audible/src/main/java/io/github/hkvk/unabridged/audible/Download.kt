package io.github.hkvk.unabridged.audible

import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.MapSerializer
import kotlinx.serialization.builtins.serializer

/** Where a book's download is. A book without one isn't on the phone. */
sealed interface Download {
    /** For its turn, or for a network. It starts by itself. */
    data object Waiting : Download

    data class Running(val fraction: Float) : Download

    /** All there, and being made playable. */
    data class Preparing(val fraction: Float) : Download

    /** Until it is started again, which goes on from here. [problem] says why, unless it was asked for. */
    data class Paused(val fraction: Float, val problem: Problem?) : Download

    data class Done(val bytes: Long) : Download
}

/** A book asked for and not finished, as it is remembered. */
@Serializable
internal data class Wanted(val title: String, val totalBytes: Long = 0, val problem: Problem? = null) {
    companion object {
        val serializer = MapSerializer(String.serializer(), serializer())
    }
}
