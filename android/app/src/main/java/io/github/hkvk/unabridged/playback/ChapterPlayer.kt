package io.github.hkvk.unabridged.playback

import androidx.media3.common.C
import androidx.media3.common.ForwardingSimpleBasePlayer
import androidx.media3.common.MediaItem
import androidx.media3.common.MediaMetadata
import androidx.media3.common.PlaybackParameters
import androidx.media3.common.Player
import androidx.media3.exoplayer.ExoPlayer
import com.google.common.util.concurrent.Futures
import com.google.common.util.concurrent.ListenableFuture
import io.github.hkvk.unabridged.Settings
import io.github.hkvk.unabridged.TrackButtons
import io.github.hkvk.unabridged.book.Book
import io.github.hkvk.unabridged.book.Covers

/**
 * Shows a book to the system as a playlist of its chapters, whatever files it is
 * made of. That gives the media controls a chapter name, place and length. The
 * next and previous buttons of headphones and cars skip or change chapter, as
 * chosen in Settings.
 */
class ChapterPlayer(
    private val exo: ExoPlayer,
    private val playback: Playback,
    private val covers: Covers,
    private val settings: Settings,
) : ForwardingSimpleBasePlayer(exo) {
    private var listed: Pair<Book, List<MediaItemData>>? = null

    /** Tells the system that something ExoPlayer doesn't know about changed. */
    fun refresh() = invalidateState()

    override fun getState(): State {
        val state = super.getState()
        val now = playback.now.value ?: return state
        val chapterStart = now.chapter.startMs
        return state.buildUpon()
            .setAvailableCommands(state.availableCommands.buildUpon().addAll(*seekCommands).build())
            .setPlaylist(chapterItems(now.book))
            .setCurrentMediaItemIndex(now.chapterIndex)
            .setContentPositionMs { (playback.positionMs - chapterStart).coerceAtLeast(0) }
            .setContentBufferedPositionMs { (playback.positionMs - chapterStart).coerceAtLeast(0) + exo.totalBufferedDuration }
            .setSeekBackIncrementMs(SKIP_MS)
            .setSeekForwardIncrementMs(SKIP_MS)
            .build()
    }

    override fun handleSeek(mediaItemIndex: Int, positionMs: Long, seekCommand: Int): ListenableFuture<*> {
        val chapters = playback.now.value?.book?.chapters.orEmpty()
        when (buttonMove(seekCommand, settings.trackButtons.value, chapters.size)) {
            ButtonMove.Back -> playback.skip(-SKIP_MS)
            ButtonMove.Forward -> playback.skip(SKIP_MS)
            ButtonMove.PreviousChapter -> playback.previousChapter()
            ButtonMove.NextChapter -> playback.nextChapter()
            null -> chapters.getOrNull(mediaItemIndex)?.let { chapter ->
                playback.jumpTo(chapter.startMs + if (positionMs == C.TIME_UNSET) 0 else positionMs)
            }
        }
        return Futures.immediateVoidFuture()
    }

    override fun handleSetPlayWhenReady(playWhenReady: Boolean): ListenableFuture<*> {
        if (playWhenReady) playback.play() else playback.pause()
        return Futures.immediateVoidFuture()
    }

    override fun handleSetPlaybackParameters(playbackParameters: PlaybackParameters): ListenableFuture<*> {
        playback.setSpeed(playbackParameters.speed)
        return Futures.immediateVoidFuture()
    }

    /** Resuming hands back the book that [Playback] has already opened, so there is nothing to load. */
    override fun handleSetMediaItems(items: List<MediaItem>, startIndex: Int, startPositionMs: Long): ListenableFuture<*> =
        Futures.immediateVoidFuture()

    private fun chapterItems(book: Book): List<MediaItemData> {
        listed?.let { (of, items) -> if (of == book) return items }
        val items = book.chapters.mapIndexed { index, chapter ->
            MediaItemData.Builder("${book.id}/$index")
                .setMediaItem(chapterItem(book, index) { setArtworkUri(covers.uri(book.id)) })
                .setDurationUs(chapter.lengthMs * 1000)
                .setIsSeekable(true)
                .build()
        }
        listed = book to items
        return items
    }
}

internal enum class ButtonMove { Back, Forward, PreviousChapter, NextChapter }

/**
 * What a media button does in a book with [chapters]. Null when [seekCommand] names a place to go to.
 * Without chapters to move between, next and previous always skip.
 */
internal fun buttonMove(seekCommand: Int, choice: TrackButtons, chapters: Int): ButtonMove? {
    val byChapter = choice == TrackButtons.Chapter && chapters > 1
    return when (seekCommand) {
        Player.COMMAND_SEEK_BACK -> ButtonMove.Back
        Player.COMMAND_SEEK_FORWARD -> ButtonMove.Forward
        Player.COMMAND_SEEK_TO_PREVIOUS, Player.COMMAND_SEEK_TO_PREVIOUS_MEDIA_ITEM ->
            if (byChapter) ButtonMove.PreviousChapter else ButtonMove.Back
        Player.COMMAND_SEEK_TO_NEXT, Player.COMMAND_SEEK_TO_NEXT_MEDIA_ITEM ->
            if (byChapter) ButtonMove.NextChapter else ButtonMove.Forward
        else -> null
    }
}

private val seekCommands = intArrayOf(
    Player.COMMAND_SEEK_IN_CURRENT_MEDIA_ITEM,
    Player.COMMAND_SEEK_TO_MEDIA_ITEM,
    Player.COMMAND_SEEK_BACK,
    Player.COMMAND_SEEK_FORWARD,
    Player.COMMAND_SEEK_TO_PREVIOUS,
    Player.COMMAND_SEEK_TO_PREVIOUS_MEDIA_ITEM,
    Player.COMMAND_SEEK_TO_NEXT,
    Player.COMMAND_SEEK_TO_NEXT_MEDIA_ITEM,
)

/** A chapter as system surfaces show it: the book first, then the chapter and who wrote the book. */
fun chapterItem(book: Book, index: Int, artwork: MediaMetadata.Builder.() -> Unit): MediaItem {
    val chapter = book.chapters[index]
    val about = MediaMetadata.Builder()
        .setTitle(book.title)
        .setArtist(listOf(chapter.title, book.author).filter { it.isNotEmpty() && it != book.title }.joinToString(", "))
        .setAlbumTitle(chapter.title)
        .setSubtitle(chapter.title)
        .setDurationMs(chapter.lengthMs)
        .setTrackNumber(index + 1)
        .setTotalTrackCount(book.chapters.size)
        .setIsPlayable(true)
        .setIsBrowsable(false)
        .setMediaType(MediaMetadata.MEDIA_TYPE_AUDIO_BOOK_CHAPTER)
        .apply(artwork)
    return MediaItem.Builder().setMediaId("${book.id}/$index").setMediaMetadata(about.build()).build()
}
