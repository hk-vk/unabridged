package io.github.hkvk.unabridged.ui.kit

import androidx.compose.runtime.BroadcastFrameClock
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class SlideTest {
    private val clock = BroadcastFrameClock()
    private val slide = Slide(0f, CoroutineScope(Dispatchers.Unconfined + clock), response = 0.42f)
    private var time = 0L

    private fun frames(count: Int) = List(count) {
        time += 16_000_000
        clock.sendFrame(time)
        slide.value
    }

    @Test
    fun `it stops where it was sent`() {
        slide.go(1f)
        val seen = frames(90)
        assertTrue(seen.all { it in 0f..1f })
        assertEquals(1f, seen.last())
    }

    @Test
    fun `caught half way it turns around without standing still`() {
        slide.go(1f)
        val before = frames(6)
        slide.go(0f)
        val after = frames(90)
        // The first frame of a new run only starts its clock.
        val steps = (listOf(before.last()) + after.drop(1).take(6)).zipWithNext { a, b -> b - a }
        assertTrue(steps.toString(), steps.first() > 0 && steps.none { it == 0f })
        assertEquals(0f, after.last())
    }
}
