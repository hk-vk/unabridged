package io.github.hkvk.unabridged.readalong.engine

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

class SavedTextClearRangeTest {
    @get:Rule
    val folder = TemporaryFolder()

    @Test
    fun clearRangeRemovesOnlyOverlappingChapterPieces() {
        val file = folder.newFile("en-pack-60000.jsonl")
        val saved = SavedText(file)
        saved.add(Piece(0L, 10_000L, listOf(HeardWord("Chapter", 0, 500))))
        saved.add(Piece(10_000L, 25_000L, listOf(HeardWord("Middle", 10_000, 10_500))))
        saved.add(Piece(25_000L, 40_000L, listOf(HeardWord("Later", 25_000, 25_500))))

        // Clear only the middle chapter [10s, 25s).
        saved.clearRange(10_000L, 25_000L)
        val kept = saved.read()
        assertEquals(listOf(0L to 10_000L, 25_000L to 40_000L), kept.map { it.fromMs to it.toMs })

        // Clearing everything removes the file cleanly.
        saved.clearRange(0L, 60_000L)
        assertFalse(file.exists())
    }
}
