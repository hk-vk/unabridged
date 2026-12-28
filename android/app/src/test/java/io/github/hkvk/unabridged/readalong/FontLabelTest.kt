package io.github.hkvk.unabridged.readalong

import org.junit.Assert.assertEquals
import org.junit.Test

class FontLabelTest {
    @Test
    fun `a font file is named without what only says it is the usual cut`() {
        assertEquals("Merriweather Sans", fontLabel("Merriweather_Sans-Regular.ttf"))
        assertEquals("Inter", fontLabel("Inter-VariableFont_opsz,wght.ttf"))
        assertEquals("OpenDyslexic Bold", fontLabel("OpenDyslexic-Bold.otf"))
        assertEquals("Regular", fontLabel("Regular.ttf"))
    }
}
