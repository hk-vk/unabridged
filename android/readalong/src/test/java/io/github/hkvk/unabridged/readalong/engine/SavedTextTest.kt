package io.github.hkvk.unabridged.readalong.engine

import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

class SavedTextTest {
    @get:Rule
    val folder = TemporaryFolder()

    private val first = Piece(0, 30_000, listOf(HeardWord("“Hello,” she said.", 100, 900)))
    private val second = Piece(30_000, 60_000, emptyList())
    private val file by lazy { folder.root.resolve("book/en.jsonl") }

    @Test
    fun `goes on after a restart`() {
        SavedText(file).add(first)
        SavedText(file).add(second)
        assertEquals(listOf(first, second), SavedText(file).read())
    }

    @Test
    fun `a write that was cut off costs only its own piece`() {
        SavedText(file).add(first)
        file.appendText("""{"from":30000,"to":600""")
        assertEquals(listOf(first), SavedText(file).read())

        SavedText(file).add(second)
        assertEquals(listOf(first, second), SavedText(file).read())
    }

    @Test
    fun `a stream and a later download share their text`() {
        SavedText.of(folder.root, "English", 3_600_000).add(first)
        assertEquals(listOf(first), SavedText.of(folder.root, "English", 3_600_900).read())
        assertEquals("another recording", emptyList<Piece>(), SavedText.of(folder.root, "English", 3_700_000).read())
        assertEquals("another engine's", listOf(first), SavedText.of(folder.root, listOf("Better", "English"), 3_600_000).read())
        assertEquals("another language", emptyList<Piece>(), SavedText.of(folder.root, "French", 3_600_000).read())
    }

    @Test
    fun `what Whisper wrote keeps its lines when a pack goes on with it`() {
        val whispers = "English-${SpeechModel.OtherLanguages.id}"
        // From before a piece said whether its words have times.
        SavedText.of(folder.root, whispers, 3_600_000).add(first)
        val text = SavedText.of(folder.root, listOf("English-en-ru-uk", whispers), 3_600_000)
        text.add(Piece(30_000, 60_000, listOf(HeardWord("Nobody waved back.", 30_100, 30_900)), timesWords = true))
        assertEquals(listOf(false, true), TimedText.ofBroken(text.readBroken()).lines.map { it.timesWords })
    }

    @Test
    fun `a new book has no text`() = assertEquals(emptyList<Piece>(), SavedText(file).read())

    @Test
    fun `readBroken sorts out-of-order pieces chronologically and ignores truncated lines`() {
        val late = Piece(60_000, 90_000, listOf(HeardWord("Later.", 60_500, 61_000)))
        SavedText(file).add(late)
        SavedText(file).add(first)
        file.appendText("""{"from":90000,"to":""")

        val broken = SavedText(file).readBroken()
        assertEquals(listOf(0L, 60_000L), broken.map { it.fromMs })
        val text = TimedText.ofBroken(broken)
        assertEquals(true, text.covers(500L))
        assertEquals(true, text.covers(60_700L))
        assertEquals(0, text.lineAt(500L))
        assertEquals(1, text.lineAt(60_700L))
    }
}
