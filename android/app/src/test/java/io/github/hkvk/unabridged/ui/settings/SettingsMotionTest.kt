package io.github.hkvk.unabridged.ui.settings

import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Test

class SettingsMotionTest {
    // Nothing runs in it, so what is open is all there is to see.
    private val motion = SettingsMotion(CoroutineScope(Job().apply { cancel() }))
    private val open get() = motion.layers.filter { it.isOpen }.map { it.screen }

    @Test
    fun `going back returns to the screen it was opened from`() {
        motion.open()
        motion.open(SettingsScreen.WhatsNew)
        motion.open(SettingsScreen.Feedback)
        motion.back()
        assertEquals(listOf(SettingsScreen.Main, SettingsScreen.WhatsNew), open)
        motion.back()
        motion.back()
        assertFalse(motion.isOpen)
    }

    @Test
    fun `closing takes every screen away`() {
        motion.open()
        motion.open(SettingsScreen.SignIn)
        motion.close()
        assertFalse(motion.isOpen)
    }

    @Test
    fun `opening the same screen twice opens it once`() {
        motion.open(SettingsScreen.SignIn)
        motion.open(SettingsScreen.SignIn)
        assertEquals(listOf(SettingsScreen.SignIn), open)
    }
}
