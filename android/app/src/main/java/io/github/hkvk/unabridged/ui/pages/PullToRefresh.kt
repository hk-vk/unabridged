package io.github.hkvk.unabridged.ui.pages

import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.input.nestedscroll.NestedScrollConnection
import androidx.compose.ui.input.nestedscroll.NestedScrollSource
import androidx.compose.ui.unit.Velocity

/** Calls [onRefresh] when a page at its top is pulled down by [distance] and let go. */
class PullToRefresh(private val distance: Float, private val enabled: () -> Boolean, private val onRefresh: () -> Unit) : NestedScrollConnection {
    private var pulled = 0f

    override fun onPostScroll(consumed: Offset, available: Offset, source: NestedScrollSource): Offset {
        if (source == NestedScrollSource.UserInput) pulled = if (consumed.y < 0) 0f else pulled + available.y.coerceAtLeast(0f)
        return Offset.Zero
    }

    override suspend fun onPreFling(available: Velocity): Velocity {
        if (pulled >= distance && enabled()) onRefresh()
        pulled = 0f
        return Velocity.Zero
    }
}
