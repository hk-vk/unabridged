package io.github.hkvk.unabridged.readalong

import io.github.hkvk.unabridged.readalong.engine.SpokenLanguage
import io.github.hkvk.unabridged.readalong.engine.TimedLine
import io.github.hkvk.unabridged.readalong.engine.TimedText
import io.github.hkvk.unabridged.readalong.engine.TimedWord
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class BookVocabularyTest {
    @Test
    fun extractsRareNamesAndSurnamesAndSkipsBoilerplate() {
        val terms = BookVocabulary.extractLocalTerms(
            title = "The Covenant of Water",
            author = "Abraham Verghese",
            narrator = "Abraham Verghese",
            chapters = listOf("Opening Credits", "Chapter 1", "Chapter 2: Parambil", "III: Travancore"),
            enrichedTerms = listOf("Kottayam", "Digby Kilgour"),
        )
        assertTrue(terms.contains("Abraham Verghese"))
        assertTrue(terms.contains("Verghese"))
        assertTrue(terms.contains("Parambil"))
        assertTrue(terms.contains("Travancore"))
        assertTrue(terms.contains("Kottayam"))
        assertTrue(terms.contains("Kilgour"))
        assertFalse(terms.contains("Opening Credits"))
        assertFalse(terms.contains("Chapter 1"))
    }

    @Test
    fun phoneticAlignerFixesNamesWithoutFalsePositivesAndSkipsMalayalam() {
        val terms = listOf(
            "Abraham Verghese",
            "Verghese",
            "Kottayam",
            "Ayemenem",
            "Arundhati Roy",
            "Mariamma",
        )
        val line = TimedLine(
            listOf(
                TimedWord("By", 0, 200),
                TimedWord("Abraham", 200, 600),
                TimedWord("Virgiz.", 600, 1000),
                TimedWord("For", 1000, 1200),
                TimedWord("Mariam", 1200, 1600),
                TimedWord("in", 1600, 1800),
                TimedWord("cotteym", 1800, 2300),
                TimedWord("near", 2300, 2600),
                TimedWord("Arun", 2600, 2900),
                TimedWord("Dati", 2900, 3200),
                TimedWord("Roy.", 3200, 3600),
            ),
        )
        val aligned = BookVocabulary.align(TimedText.of(listOf(line), 4000), terms, SpokenLanguage.English)
        val words = aligned.lines.first().words
        assertEquals("By Abraham Verghese. For Mariam in Kottayam near Arundhati Roy.", aligned.lines.first().text)
        // Merged "Arun Dati" preserves [2600, 3200] span.
        val arundhati = words.first { it.text == "Arundhati" }
        assertEquals(2600L, arundhati.startMs)
        assertEquals(3200L, arundhati.endMs)

        // Malayalam transcripts are never rewritten by the Latin phonetic aligner.
        val mlLine = TimedLine(listOf(TimedWord("കോട്ടയം", 0, 800)))
        val mlOut = BookVocabulary.align(TimedText.of(listOf(mlLine), 1000), terms, SpokenLanguage.Malayalam)
        assertEquals("കോട്ടയം", mlOut.lines.first().text)

        // Malayalam article extraction preserves trailing virama (ചന്ദ്രക്കല).
        val mlTerms = BookVocabulary.termsFromArticle(
            "പച്ച മഞ്ഞ ചുവപ്പ് നോവലിൽ ഉപലേന്ദു ചാറ്റർജി ഡാനിഷ്പേട്ട് റെയിൽവേ അന്വേഷിക്കുന്നു.",
            "ml",
        )
        assertTrue(mlTerms.contains("ഉപലേന്ദു"))
        assertTrue(mlTerms.contains("ഡാനിഷ്പേട്ട്"))

        // Must never cross sentence boundaries, force-capitalize common lowercase words,
        // or corrupt accented non-English languages.
        val proseTerms = listOf("Grant", "Shadow", "Parambil", "Carter", "Arundhati Roy", "Müller")
        val proseLine = TimedLine(
            "They will grant a quarter preamble in shadow. Arun. Dati Roy paused."
                .split(' ')
                .mapIndexed { idx, w -> TimedWord(w, idx * 200L, (idx + 1) * 200L) },
        )
        val proseOut = BookVocabulary.align(TimedText.of(listOf(proseLine), 4000), proseTerms, SpokenLanguage.English)
        assertEquals(
            "They will grant a quarter preamble in shadow. Arun. Dati Roy paused.",
            proseOut.lines.first().text,
        )
        val deLine = TimedLine(listOf(TimedWord("Herr", 0, 200), TimedWord("Möller", 200, 500)))
        val deOut = BookVocabulary.align(TimedText.of(listOf(deLine), 1000), proseTerms, SpokenLanguage.German)
        assertEquals("Herr Möller", deOut.lines.first().text)

        // Leading-article book titles and lowercase prose must never be corrupted.
        val titleTerms = listOf("The Stand", "The Trial", "The Stranger", "The Castle", "The Outsider", "Dark Tower")
        val trickyText = "He tried to stand up down the trail past the stronger man on the coastal road near the outside door of a dark tower."
        val trickyLine = TimedLine(trickyText.split(' ').mapIndexed { idx, w -> TimedWord(w, idx * 200L, (idx + 1) * 200L) })
        val trickyOut = BookVocabulary.align(TimedText.of(listOf(trickyLine), 6000), titleTerms, SpokenLanguage.English)
        assertEquals(trickyText, trickyOut.lines.first().text)

        // Indic titles with Virama conjuncts must match Wikipedia hits cleanly.
        assertTrue(BookVocabulary.titleMatchesHit("പച്ച മഞ്ഞ ചുവപ്പ്", "പച്ച മഞ്ഞ ചുവപ്പ് (നോവൽ)"))
        assertTrue(BookVocabulary.titleMatchesHit("धर्म", "धर्म"))

        // Non-Latin surnames must not be classified as common English words.
        val ruTerms = BookVocabulary.extractLocalTerms("Преступление и наказание", "Фёдор Достоевский", "", emptyList())
        assertTrue(ruTerms.contains("Достоевский"))
    }
}
