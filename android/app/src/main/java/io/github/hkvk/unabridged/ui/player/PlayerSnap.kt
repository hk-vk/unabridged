package io.github.hkvk.unabridged.ui.player

import kotlin.math.abs

/** The three places the player rests, along one continuous drag. */
const val DOCKED = 0
const val PLAYER = 1
const val READING = 2

/**
 * Turns finger travel into the player's stage and back. The two steps have
 * different lengths, so the player always stays under the finger.
 */
data class PlayerTravel(val openPx: Float, val readPx: Float) {
    fun pxAt(stage: Float): Float = if (stage < 1) stage * openPx else openPx + (stage - 1) * readPx

    fun stageAt(px: Float): Float = if (px < openPx) px / openPx else 1 + (px - openPx) / readPx

    /** A spring speed in stages for a finger speed in pixels, both upwards. */
    fun stageSpeed(stage: Float, pxPerSecond: Float): Float = pxPerSecond / if (stage < 1) openPx else readPx

    /** Where a release settles: the nearest stage to where the finger was heading. */
    fun settle(stage: Float, upwardPxPerSecond: Float, reach: IntRange): Int {
        val heading = pxAt(stage) + upwardPxPerSecond * 0.4f
        return reach.minBy { abs(pxAt(it.toFloat()) - heading) }
    }
}

/** One drag goes to a neighbouring stage at most. */
fun dragReach(from: Int, last: Int): IntRange = (from - 1).coerceAtLeast(DOCKED)..(from + 1).coerceAtMost(last)
