package io.github.hkvk.unabridged.importing

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class SkippedTest {
    @Test
    fun `goes by the kind of file`() {
        assertEquals(Skip.Archive, Skip.of("Dune.ZIP"))
        assertEquals(Skip.Audible, Skip.of("Dune.aax"))
        assertNull(Skip.of("Dune.m4b"))
        assertNull(Skip.of("zip"))
    }

    @Test
    fun `names one file and counts several`() {
        assertEquals("Dune.epub is an ebook, not audio.", skippedInWords(listOf("Dune.epub" to Skip.Ebook), anyAdded = false))
        val two = listOf("1.zip" to Skip.Archive, "2.zip" to Skip.Archive)
        assertEquals("2 files are compressed. Extract them first, then add the folders they make.", skippedInWords(two, anyAdded = false))
    }

    @Test
    fun `an ebook beside the audio isn't worth a word`() {
        val both = listOf("Dune.pdf" to Skip.Ebook, "Part 2.zip" to Skip.Archive)
        assertEquals("Part 2.zip is compressed. Extract it first, then add the folder it makes.", skippedInWords(both, anyAdded = true))
        assertNull(skippedInWords(both.take(1), anyAdded = true))
    }
}
