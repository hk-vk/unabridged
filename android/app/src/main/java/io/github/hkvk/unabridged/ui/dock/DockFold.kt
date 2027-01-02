package io.github.hkvk.unabridged.ui.dock

import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.input.nestedscroll.NestedScrollConnection
import androidx.compose.ui.input.nestedscroll.NestedScrollSource
import kotlin.math.abs

private const val CLEAR_DISTANCE = 24f

/** Folds the dock away as a page scrolls down, and brings it back on the way up or at the top. */
class DockFold(private val dock: DockMotion, density: Float, private val folds: () -> Boolean) : NestedScrollConnection {
    private val rule = FoldRule(CLEAR_DISTANCE * density)

    override fun onPostScroll(consumed: Offset, available: Offset, source: NestedScrollSource): Offset {
        val shrinks = if (available.y > 0) false else rule.scrolled(-consumed.y)
        if (shrinks != null && folds()) dock.setShrunk(shrinks)
        return Offset.Zero
    }
}

/** Waits for a clear [distance] in one direction, so a small wobble of the finger changes nothing. */
class FoldRule(private val distance: Float) {
    private var gone = 0f

    /** Takes how far the page just moved down, and says whether to fold or unfold, or null to leave it. */
    fun scrolled(down: Float): Boolean? {
        gone = if (gone * down < 0) down else gone + down
        if (abs(gone) < distance) return null
        return (gone > 0).also { gone = 0f }
    }
}
