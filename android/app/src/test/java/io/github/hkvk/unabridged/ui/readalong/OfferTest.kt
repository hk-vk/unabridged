package io.github.hkvk.unabridged.ui.readalong

import io.github.hkvk.unabridged.readalong.engine.SpeechModel
import io.github.hkvk.unabridged.readalong.engine.SpokenLanguage
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class OfferTest {
    @Test
    fun `says what else a download reads`() {
        val malayalam = SpokenLanguage.Malayalam
        assertEquals("Also reads Tamil, Telugu and Kannada.", alsoReads(malayalam.models.single(), malayalam))
        val german = SpokenLanguage.German
        assertEquals("Also reads French.", alsoReads(german.models.first(), german))
        val korean = SpokenLanguage.Korean
        assertNull(alsoReads(korean.models.first(), korean))
    }

    @Test
    fun `says how the options differ`() {
        val german = SpokenLanguage.German
        assertEquals("Smallest, and needs the least memory. Lights each word. Also reads French.", noteOn(german.models.first(), german))
        assertEquals("Lights whole lines, not words. Also reads 14 more languages.", noteOn(SpeechModel.OtherLanguages, german))
    }
}
