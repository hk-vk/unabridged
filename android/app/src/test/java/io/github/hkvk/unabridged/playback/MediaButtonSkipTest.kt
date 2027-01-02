package io.github.hkvk.unabridged.playback

import androidx.media3.common.Player
import io.github.hkvk.unabridged.TrackButtons
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class MediaButtonSkipTest {
    private val next = listOf(Player.COMMAND_SEEK_TO_NEXT, Player.COMMAND_SEEK_TO_NEXT_MEDIA_ITEM)
    private val previous = listOf(Player.COMMAND_SEEK_TO_PREVIOUS, Player.COMMAND_SEEK_TO_PREVIOUS_MEDIA_ITEM)

    @Test
    fun `next and previous on headphones skip or change chapter, as chosen`() {
        for (button in next) {
            assertEquals(ButtonMove.Forward, buttonMove(button, TrackButtons.Skip, chapters = 9))
            assertEquals(ButtonMove.NextChapter, buttonMove(button, TrackButtons.Chapter, chapters = 9))
        }
        for (button in previous) {
            assertEquals(ButtonMove.Back, buttonMove(button, TrackButtons.Skip, chapters = 9))
            assertEquals(ButtonMove.PreviousChapter, buttonMove(button, TrackButtons.Chapter, chapters = 9))
        }
    }

    @Test
    fun `they still skip in a book of one chapter`() {
        assertEquals(ButtonMove.Forward, buttonMove(Player.COMMAND_SEEK_TO_NEXT, TrackButtons.Chapter, chapters = 1))
        assertEquals(ButtonMove.Back, buttonMove(Player.COMMAND_SEEK_TO_PREVIOUS, TrackButtons.Chapter, chapters = 1))
    }

    @Test
    fun `the 30 second buttons always skip, and dragging the system's bar goes to that place`() {
        assertEquals(ButtonMove.Forward, buttonMove(Player.COMMAND_SEEK_FORWARD, TrackButtons.Chapter, chapters = 9))
        assertEquals(ButtonMove.Back, buttonMove(Player.COMMAND_SEEK_BACK, TrackButtons.Chapter, chapters = 9))
        assertNull(buttonMove(Player.COMMAND_SEEK_IN_CURRENT_MEDIA_ITEM, TrackButtons.Chapter, chapters = 9))
    }
}
