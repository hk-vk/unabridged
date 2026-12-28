package io.github.hkvk.unabridged.audible

import org.junit.Assert.assertEquals
import org.junit.Test

class LanguagesTest {
    private fun book(language: String?) =
        BookDetails("A", "A", null, emptyList(), emptyList(), emptyList(), null, null, null, language = language)

    @Test
    fun `the most common language comes first and the choice stays`() {
        val books = listOf("german", "english", "german", null).map(::book)
        assertEquals(listOf("german", "english", "french"), languagesOf(books, "french"))
        assertEquals(listOf("german", "english"), languagesOf(books, null))
    }

    @Test
    fun `a language reads as words`() = assertEquals("Mandarin chinese", languageLabel("mandarin_chinese"))
}
