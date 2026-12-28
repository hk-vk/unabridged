package io.github.hkvk.unabridged.ui.dock

import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.util.lerp

const val DOCK_HEIGHT = 60f
private const val GAP = 8f
private const val STEP = DOCK_HEIGHT + GAP
private const val WIDEST = 480f

/** Where the dock's three pieces sit, in dp: the tab bar, search, and the player above them. */
data class DockLayout(val left: Float, val width: Float, val barTop: Float) {
    /** The docked player, which slides between the tab bar and search as they shrink. */
    fun player(shrunk: Float): Rect {
        val inset = STEP * shrunk
        val top = barTop - STEP * (1 - shrunk)
        return Rect(left + inset, top, left + width - inset, top + DOCK_HEIGHT)
    }

    /** [small] takes the tab bar down to one round button. */
    fun barWidth(small: Float): Float = lerp(width - STEP, DOCK_HEIGHT, small)

    /** [open] stretches the search button into a field. */
    fun searchWidth(open: Float): Float = lerp(DOCK_HEIGHT, width - STEP, open)

    fun tabWidth(tabs: Int): Float = (barWidth(0f) - 2 * TAB_INSET) / tabs

    /** What a page leaves free at its end so nothing hides behind the dock. */
    fun clearance(height: Float): Float = height - player(0f).top + 24

    companion object {
        const val TAB_INSET = 4f
    }
}

/** [bottomInset] is the navigation bar, or the keyboard when it is up. */
fun dockLayout(width: Float, height: Float, bottomInset: Float): DockLayout {
    val dock = minOf(width - 24, WIDEST)
    return DockLayout((width - dock) / 2, dock, height - maxOf(18f, bottomInset + 4) - DOCK_HEIGHT)
}
