package io.github.hkvk.unabridged.ui.player

import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import io.github.hkvk.unabridged.ui.kit.Slide
import kotlin.math.abs
import kotlinx.coroutines.CoroutineScope

/** Moves the player between the dock, the full player and read along as one piece. */
@Stable
class PlayerMotion(scope: CoroutineScope) {
    private val slide = Slide(DOCKED.toFloat(), scope, response = 0.42f)

    var travel = PlayerTravel(1f, 1f)

    /** The furthest stage: read along only when the book has text. */
    var last = PLAYER

    /** Where it rests, or is heading. */
    var stage by mutableStateOf(DOCKED)
        private set

    /** Whether read along shows a search instead of the text. */
    var searching by mutableStateOf(false)

    /** Whether the cover is dark at the top, where the clock and the icons are. */
    var coverIsDark by mutableStateOf(false)

    private var reach = DOCKED..PLAYER

    /** 0 in the dock, 1 as the full player. */
    val open: Float get() = slide.value.coerceIn(0f, 1f)

    /** 0 as the player, 1 in read along. */
    val reading: Float get() = (slide.value - 1).coerceIn(0f, 1f)

    val moving: Boolean get() = slide.moving

    fun go(to: Int, speed: Float = 0f) {
        stage = to
        if (to != READING) searching = false
        slide.go(to.toFloat(), speed)
    }

    fun grab() {
        reach = dragReach(stage, last)
        slide.follow(slide.value)
    }

    fun drag(downPx: Float) {
        val to = travel.stageAt(travel.pxAt(slide.value) - downPx)
        slide.follow(to.coerceIn(reach.first.toFloat(), reach.last.toFloat()))
    }

    /** Returns true when the release moves to another stage. */
    fun release(downPxPerSecond: Float): Boolean {
        val from = stage
        // A touch that only stopped the movement lets it carry on.
        val to = if (abs(downPxPerSecond) < 1f && abs(slide.value - from) < 0.01f) from
        else travel.settle(slide.value, -downPxPerSecond, reach)
        go(to, travel.stageSpeed(slide.value, -downPxPerSecond))
        return to != from
    }

    /** Leans towards the stage below as the back gesture goes on. */
    fun leanBack(progress: Float) = slide.follow(stage - 0.18f * progress)

    fun back() = go(stage - 1)

    fun stay() = go(stage)
}
