package io.github.hkvk.unabridged.ui.dock

import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.input.nestedscroll.NestedScrollConnection
import androidx.compose.ui.input.nestedscroll.NestedScrollSource
import io.github.hkvk.unabridged.ui.kit.Slide
import kotlinx.coroutines.CoroutineScope

enum class Tab { Home, Library }

/** The chosen tab, whether search is open, and how the dock moves between its shapes. */
@Stable
class DockMotion(scope: CoroutineScope) {
    private val shrink = Slide(0f, scope, response = 0.42f)
    private val search = Slide(0f, scope, response = 0.42f)
    private val bubble = Slide(0f, scope, response = 0.36f, damping = 0.78f)
    private val lift = Slide(0f, scope, response = 0.24f, damping = 0.8f)

    var tab by mutableStateOf(Tab.Home)
        private set
    var searching by mutableStateOf(false)
        private set

    /** 1 when scrolling has made room by folding the player into the tab bar. */
    val shrunk: Float get() = (shrink.value * (1 - searchOpen)).coerceIn(0f, 1f)
    val searchOpen: Float get() = search.value.coerceIn(0f, 1f)

    /** 1 when the tab bar is one round button, for either reason. */
    val small: Float get() = maxOf(shrunk, searchOpen)

    /** Where the bubble is, counted in tabs. It may swing a little past one. */
    val bubbleAt: Float get() = bubble.value
    val bubbleSpeed: Float get() = bubble.velocity
    val lifted: Float get() = lift.value.coerceIn(0f, 1f)

    fun choose(tab: Tab) {
        this.tab = tab
        searching = false
        search.go(0f)
        shrink.go(0f)
        moveBubble(tab.ordinal.toFloat())
    }

    fun openSearch() {
        searching = true
        search.go(1f)
        shrink.go(0f)
    }

    fun setShrunk(on: Boolean) {
        if (shrink.target != if (on) 1f else 0f) shrink.go(if (on) 1f else 0f)
    }

    fun moveBubble(to: Float) = bubble.go(to, overshoot = true)

    fun lift(up: Boolean) = lift.go(if (up) 1f else 0f, overshoot = true)

    /** Folds the dock away as a page scrolls down, and brings it back on the way up. */
    val scrolling = object : NestedScrollConnection {
        override fun onPostScroll(consumed: Offset, available: Offset, source: NestedScrollSource): Offset {
            if (consumed.y < -5) setShrunk(true) else if (consumed.y > 5 || available.y > 0) setShrunk(false)
            return Offset.Zero
        }
    }
}
