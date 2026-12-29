package io.github.hkvk.unabridged.audible

import kotlin.math.abs
import kotlinx.serialization.Serializable

/** Two places this close aren't worth asking about. */
private const val SAME_PLACE_MS = 30_000L

/** Audible may still answer with a place from before the last, so a few are remembered. */
private const val REMEMBERED = 8

/** Where a book was last heard on this phone, and what this phone knows of Audible's place for it. */
@Serializable
internal data class KeptPlace(
    val positionMs: Long,
    /** The place this phone and Audible last agreed on. */
    val agreedMs: Long? = null,
    /** Places Audible has that came from here, or that the listener has been asked about. */
    val seenMs: List<Long> = emptyList(),
) {
    val unsent: Boolean get() = positionMs != agreedMs

    fun seeing(placeMs: Long) = copy(seenMs = (seenMs - placeMs + placeMs).takeLast(REMEMBERED))

    fun agreeing(placeMs: Long) = seeing(placeMs).copy(agreedMs = placeMs)

    /**
     * Whether another device moved the book to [placeMs], somewhere else than
     * here. Goes by the places alone, as clocks differ between devices.
     */
    fun movedElsewhere(placeMs: Long) =
        placeMs != agreedMs && placeMs !in seenMs && abs(placeMs - positionMs) > SAME_PLACE_MS
}

/** Where another device left a book, until this phone takes the place over or the listener says to stay. */
@Serializable
data class Elsewhere(
    val positionMs: Long,
    /** When Audible got the place, if it says. It never says from which device. */
    val heardAt: Long?,
    /** The book was heard here too since the two last agreed. */
    val bothMoved: Boolean,
)
