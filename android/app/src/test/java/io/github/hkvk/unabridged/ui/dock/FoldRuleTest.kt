package io.github.hkvk.unabridged.ui.dock

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class FoldRuleTest {
    private val rule = FoldRule(24f)

    @Test
    fun `a clear distance folds, and the same back unfolds`() {
        assertNull(rule.scrolled(20f))
        assertEquals(true, rule.scrolled(4f))
        assertNull(rule.scrolled(-23f))
        assertEquals(false, rule.scrolled(-1f))
    }

    @Test
    fun `a wobbling finger changes nothing`() {
        repeat(20) {
            assertNull(rule.scrolled(15f))
            assertNull(rule.scrolled(-15f))
        }
    }

    @Test
    fun `a fling asks for the same thing all the way`() {
        val asked = List(30) { rule.scrolled(90f - it * 3) }.filterNotNull().toSet()
        assertEquals(setOf(true), asked)
    }

    @Test
    fun `unfolded by a tap, it takes a clear distance again`() {
        assertEquals(true, rule.scrolled(200f))
        assertNull(rule.scrolled(10f))
    }
}
