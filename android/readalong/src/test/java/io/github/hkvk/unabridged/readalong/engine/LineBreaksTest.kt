package io.github.hkvk.unabridged.readalong.engine

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class LineBreaksTest {
    private fun words(text: String) = text.split(' ').mapIndexed { index, word -> HeardWord(word, index * 300L, index * 300L + 250) }

    private fun lines(text: String) = breakLines(words(text)).map { line -> line.words.joinToString(" ") { it.text } }

    @Test
    fun `breaks a long sentence at its comma`() {
        assertEquals(
            listOf("Alice was beginning to get very tired of her sister,", "and of having nothing to do on the bank."),
            lines("Alice was beginning to get very tired of her sister, and of having nothing to do on the bank."),
        )
    }

    @Test
    fun `starts a line with each sentence, but not after a word or two`() {
        assertEquals(
            listOf("Oh dear! Oh dear!", "I shall be late!"),
            lines("Oh dear! Oh dear! I shall be late!"),
        )
    }

    @Test
    fun `a title stays with its name`() {
        assertEquals(
            listOf("She wrote a letter to Mr. Bennet.", "Nobody answered it."),
            lines("She wrote a letter to Mr. Bennet. Nobody answered it."),
        )
        val long = lines("She had been waiting all morning for a letter from Mr. Bennet about the dance at the hall.")
        assertTrue(long.size > 1 && long.none { it.endsWith("Mr.") })
    }

    @Test
    fun `shares a line's time out when the model gives none for the words`() {
        val words = Transcript(listOf(Spoken("One, two.", 1_000, 2_300)), emptyList()).wordsAt(10_000)
        assertEquals(listOf("One,", "two."), words.map { it.text })
        assertEquals(11_000L, words[0].startMs)
        assertEquals(12_300L, words[1].endMs)
        assertTrue(words[1].startMs > words[0].endMs)
    }

    @Test
    fun `word times never go backwards`() {
        val spoken = listOf(Spoken("a", 500, 600), Spoken("b", 400, 450), Spoken(" ", 600, 700))
        assertEquals(listOf(500L, 500L), Transcript(emptyList(), spoken).wordsAt(0).map { it.startMs })
    }
}
