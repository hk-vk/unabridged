package io.github.hkvk.unabridged.ui.settings

import io.github.hkvk.unabridged.readalong.addedAfter
import io.github.hkvk.unabridged.readalong.engine.ModelState
import io.github.hkvk.unabridged.readalong.engine.SpeechModel
import io.github.hkvk.unabridged.readalong.engine.SpokenLanguage
import org.junit.Assert.assertEquals
import org.junit.Test

class SpeechRowsTest {
    private val pack = SpokenLanguage.Malayalam.models.first()

    @Test
    fun `a pack goes by the language the listener wants, or else by all it reads`() {
        assertEquals("Malayalam", pack.nameFor(listOf(SpokenLanguage.English, SpokenLanguage.Malayalam)))
        assertEquals("Tamil, Telugu, Kannada, Malayalam", pack.nameFor(listOf(SpokenLanguage.English)))
    }

    @Test
    fun `adding another language of the same pack renames it`() {
        val added = addedAfter(SpokenLanguage.Malayalam, setOf(SpokenLanguage.Tamil, SpokenLanguage.Hindi))
        assertEquals(setOf(SpokenLanguage.Hindi, SpokenLanguage.Malayalam), added)
        assertEquals("Malayalam", pack.nameFor(added))
    }

    @Test
    fun `the closed row sums up what is here`() {
        val known = listOf(SpokenLanguage.Malayalam)
        assertEquals("None added", summed(emptyMap(), known))
        assertEquals("Malayalam", summed(mapOf(pack to ModelState.Ready), known))
        assertEquals("2 added", summed(mapOf(pack to ModelState.Ready, SpeechModel.English to ModelState.Ready), known))
        assertEquals("Adding Malayalam, 40%", summed(mapOf(pack to ModelState.Downloading(0.4f), SpeechModel.English to ModelState.Ready), known))
        assertEquals("Updating Malayalam, 60%", summed(mapOf(pack to ModelState.Updating(0.6f)), known))
        assertEquals("Malayalam · Update available", summed(mapOf(pack to ModelState.Ready), known, updates = 1))
        assertEquals("one that stopped isn't here", "None added", summed(mapOf(pack to ModelState.Missing(0.4f)), known))
    }
}
