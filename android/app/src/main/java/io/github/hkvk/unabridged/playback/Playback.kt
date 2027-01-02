package io.github.hkvk.unabridged.playback

import android.content.Context
import android.net.ConnectivityManager
import android.os.SystemClock
import androidx.compose.runtime.Immutable
import androidx.media3.common.AudioAttributes
import androidx.media3.common.C
import androidx.media3.common.MediaItem
import androidx.media3.common.PlaybackException
import androidx.media3.common.Player
import androidx.media3.exoplayer.DefaultLoadControl
import androidx.media3.exoplayer.DefaultRenderersFactory
import androidx.media3.datasource.DefaultDataSource
import androidx.media3.datasource.DefaultHttpDataSource
import androidx.media3.datasource.HttpDataSource
import androidx.media3.exoplayer.ExoPlayer
import androidx.media3.exoplayer.audio.AudioSink
import androidx.media3.exoplayer.audio.DefaultAudioSink
import androidx.media3.exoplayer.upstream.DefaultAllocator
import io.github.hkvk.unabridged.Settings
import io.github.hkvk.unabridged.account.AccountPlaces
import io.github.hkvk.unabridged.account.asinOf
import io.github.hkvk.unabridged.account.inWords
import io.github.hkvk.unabridged.audible.Audible
import io.github.hkvk.unabridged.audible.AudibleException
import io.github.hkvk.unabridged.audible.Download
import io.github.hkvk.unabridged.audible.Problem
import io.github.hkvk.unabridged.audiobookshelf.AbsDataSourceFactory
import io.github.hkvk.unabridged.audiobookshelf.isAbsBookId
import io.github.hkvk.unabridged.book.Book
import io.github.hkvk.unabridged.book.Covers
import io.github.hkvk.unabridged.book.chapterIndexAt
import io.github.hkvk.unabridged.book.partPlaceAt
import io.github.hkvk.unabridged.book.positionOf
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch

const val SKIP_MS = 30_000L
private const val SAVE_EVERY_MS = 30_000L
/** Flush an active listening stats segment at least this often so long sessions aren't lost on process death. */
private const val STATS_FLUSH_EVERY_MS = 5 * 60_000L

/** With this much sound in hand the player can spare the connection. */
private const val ENOUGH_BUFFERED_MS = 15_000L

/** Pressing "previous" later than this into a chapter goes to its start instead. */
private const val RESTART_CHAPTER_AFTER_MS = 4_000L

@Immutable
data class NowPlaying(
    val book: Book,
    val chapterIndex: Int,
    val playing: Boolean,
    /** Waiting for the book's sound, though the listener has pressed play. */
    val loading: Boolean = false,
    /** Why the book can't play, in words for the listener. */
    val problem: String? = null,
) {
    val chapter get() = book.chapters[chapterIndex]
}

/**
 * Plays one book at a time and keeps its place. The screens, the media session
 * and the sleep alert all go through here. Main thread only.
 */
class Playback(
    private val context: Context,
    private val audible: Audible,
    covers: Covers,
    books: Flow<List<Book>>,
    private val places: AccountPlaces,
    private val settings: Settings,
    private val scope: CoroutineScope,
    /** Supplies `Authorization` headers for Audiobookshelf stream URLs. */
    private val absAuthHeader: (String) -> Pair<String, String>? = { null },
    /** Refreshes the Audiobookshelf access token if streaming hits HTTP 401. */
    private val absRefreshHeader: (String, String) -> Pair<String, String>? = { _, _ -> null },
    /** Allows plain `http://` only for the configured Audiobookshelf server origin. */
    private val absAllowCleartext: (String) -> Boolean = { false },
    /** Returns true when an Audiobookshelf book is downloaded locally on this phone. */
    private val isAbsDownloaded: (String) -> Boolean = { false },
    /** Closes an active Audiobookshelf streaming session when switching, closing, or finishing. */
    private val onAbsCloseSession: (bookId: String, positionMs: Long, durationMs: Long) -> Unit = { _, _, _ -> },
    /** Keeps the finished mark of a book that ended or was marked here. */
    private val onFinished: (Book) -> Unit,
) {
    val levels = SoundLevels()
    val sleep = SleepTimer(SystemClock::elapsedRealtime)
    val undo = JumpUndo(scope)

    private val httpFactory = DefaultHttpDataSource.Factory()
        .setConnectTimeoutMs(15_000)
        .setReadTimeoutMs(15_000)
        .setAllowCrossProtocolRedirects(false)

    private val exo = ExoPlayer.Builder(
        context,
        renderers(context, levels),
        audioSources(
            context,
            AbsDataSourceFactory(
                audible.dataSources(DefaultDataSource.Factory(context, httpFactory)),
                absAuthHeader,
                absRefreshHeader,
                absAllowCleartext,
            ),
        ).setLoadErrorHandlingPolicy(Reconnect()),
    )
        .setLoadControl(
            // Audiobooks are low-bitrate speech, so a 4 MB pool holds minutes of audio (even for lossless local files) without ExoPlayer's 13 MB default.
            // A stream fills it in one go and then leaves the network alone, as small top-ups never let the radio rest.
            DefaultLoadControl.Builder()
                .setAllocator(DefaultAllocator(true, 16 * 1024))
                .setBufferDurationsMs(60_000, 180_000, 500, 1_000)
                .setTargetBufferBytes(4 * 1024 * 1024)
                .setPrioritizeTimeOverSizeThresholds(false)
                .build(),
        )
        .setAudioAttributes(
            AudioAttributes.Builder().setUsage(C.USAGE_MEDIA).setContentType(C.AUDIO_CONTENT_TYPE_SPEECH).build(),
            true,
        )
        .setHandleAudioBecomingNoisy(true)
        .setWakeMode(C.WAKE_MODE_LOCAL)
        // The player sleeps until there is sound to send, instead of looking a hundred times a second.
        .experimentalSetDynamicSchedulingEnabled(true)
        .build()

    /** What the system sees: the same playback, one chapter at a time. */
    val sessionPlayer = ChapterPlayer(exo, this, covers, settings)

    private val _now = MutableStateFlow<NowPlaying?>(null)
    val now: StateFlow<NowPlaying?> = _now.asStateFlow()

    private val _seeks = MutableStateFlow(0)

    /** Goes up on every seek, for those who show the place and would otherwise miss it. */
    val seeks: StateFlow<Int> = _seeks.asStateFlow()

    private val _ended = MutableStateFlow<Book?>(null)

    /** The book that has just played to its end, until [endSeen] or something else plays. */
    val ended: StateFlow<Book?> = _ended.asStateFlow()

    fun endSeen() {
        _ended.value = null
    }

    private var watching: Job? = null
    private var savedAt = 0L
    private var spanBook: Book? = null
    private var spanStartedAtMs = 0L
    private var spanStartPosMs = 0L
    private var spanSpeed = 1f
    private var spanStreaming = false

    /** Whether the player is still getting the sound it needs next, so nothing else should use the connection or the processor. */
    val isFilling: Boolean
        get() = _now.value?.loading == true || exo.isLoading && exo.totalBufferedDuration < ENOUGH_BUFFERED_MS

    /** The place in the whole book, exact at any moment. */
    val positionMs: Long
        get() = _now.value?.book?.positionOf(exo.currentMediaItemIndex, exo.currentPosition) ?: 0

    /** The loudness [agoMs] before what is heard now. */
    fun levelAgo(agoMs: Long): Float = levels.at(exo.currentPosition - agoMs)

    init {
        exo.addListener(ExoEvents())
        exo.addListener(SoundWaits())
        exo.setPlaybackSpeed(settings.speed.value)
        scope.launch { books.collect(::follow) }
    }

    /** Loads a book at its saved place. A different book carries on playing if one already was. */
    fun open(book: Book) {
        if (_now.value?.book == book) return
        val prev = _now.value?.book
        val prevPos = positionMs
        finishSpan()
        savePlace()
        if (prev != null && prev.id != book.id && isAbsBookId(prev.id)) {
            onAbsCloseSession(prev.id, prevPos, prev.durationMs)
        }
        load(book)
    }

    fun play() {
        val book = _now.value?.book ?: return
        endSeen()
        if (!exo.playWhenReady) {
            places.followIfMoved(book)?.let { toMs ->
                val place = book.partPlaceAt(toMs)
                exo.seekTo(place.index, place.offsetMs)
                _seeks.value++
                update()
            }
        }
        if (positionMs >= book.durationMs || exo.playbackState == Player.STATE_ENDED) seek(0)
        if (exo.playbackState == Player.STATE_IDLE) exo.prepare()
        exo.play()
    }

    fun pause() = exo.pause()

    fun toggle() = if (exo.playWhenReady) pause() else play()

    /** A small step, with nothing to undo. */
    fun skip(byMs: Long) = seek(positionMs + byMs)

    /** Goes anywhere in the book, and offers the way back when it is far. */
    fun jumpTo(toMs: Long) {
        val book = _now.value?.book ?: return
        undo.jumped(book, positionMs, toMs)
        seek(toMs)
    }

    fun undoJump() {
        undo.take()?.let(::seek)
    }

    fun nextChapter() {
        val now = _now.value ?: return
        now.book.chapters.getOrNull(now.chapterIndex + 1)?.let { jumpTo(it.startMs) }
    }

    fun previousChapter() {
        val now = _now.value ?: return
        val restart = now.chapterIndex == 0 || positionMs - now.chapter.startMs > RESTART_CHAPTER_AFTER_MS
        jumpTo(now.book.chapters[if (restart) now.chapterIndex else now.chapterIndex - 1].startMs)
    }

    fun setSpeed(speed: Float) {
        val wasPlaying = exo.isPlaying
        if (wasPlaying) finishSpan()
        settings.setSpeed(speed)
        exo.setPlaybackSpeed(speed)
        if (wasPlaying) {
            _now.value?.book?.let(::beginSpan)
            scheduleWatch()
        }
    }

    fun markFinished() {
        val book = _now.value?.book ?: return
        exo.pause()
        seek(book.durationMs)
        onFinished(book)
    }

    fun startOver() = seek(0)

    /** Keeps the open book in step with the shelf, and reopens the last one after a restart. */
    private fun follow(books: List<Book>) {
        val current = _now.value?.book
        val fresh = books.find { it.id == (current?.id ?: settings.lastBookId) }
        when {
            fresh == null -> close()
            fresh != current -> {
                if (current != null) {
                    finishSpan()
                    savePlace()
                }
                load(fresh)
            }
        }
    }

    private fun load(book: Book) {
        val carryOn = exo.playWhenReady
        val start = places.startOf(book)
        val place = book.partPlaceAt(start)
        undo.clear()
        settings.lastBookId = book.id
        _now.value = NowPlaying(book, book.chapterIndexAt(start), carryOn)
        exo.setMediaItems(book.parts.map { MediaItem.fromUri(it.uri) }, place.index, place.offsetMs)
        if (carryOn) exo.prepare() else exo.stop()
        sessionPlayer.refresh()
    }

    private fun close() {
        val current = _now.value ?: return
        val pos = positionMs
        finishSpan()
        if (isAbsBookId(current.book.id)) {
            onAbsCloseSession(current.book.id, pos, current.book.durationMs)
        }
        _now.value = null
        exo.pause()
        exo.clearMediaItems()
        sleep.turnOff()
        undo.clear()
        sessionPlayer.refresh()
    }

    private fun seek(toMs: Long) {
        val book = _now.value?.book ?: return
        val wasPlaying = exo.isPlaying
        if (wasPlaying) finishSpan()
        val place = book.partPlaceAt(toMs)
        exo.seekTo(place.index, place.offsetMs)
        _seeks.value++
        update()
        savePlace()
        if (wasPlaying) {
            beginSpan(book, toMs.coerceIn(0L, book.durationMs))
            scheduleWatch()
        }
    }

    private fun update() {
        val now = _now.value ?: return
        _now.value = now.copy(chapterIndex = now.book.chapterIndexAt(positionMs), playing = exo.playWhenReady, loading = exo.playWhenReady && exo.playbackState == Player.STATE_BUFFERING)
        sessionPlayer.refresh()
    }

    private fun savePlace(now: Boolean = true) {
        val book = _now.value?.book ?: return
        // The sound may end a moment before the listed length. That is still the end.
        if (exo.playbackState == Player.STATE_ENDED) return
        savedAt = SystemClock.elapsedRealtime()
        if (positionMs < book.durationMs) places.save(book, positionMs, now)
    }

    private fun beginSpan(book: Book, atMs: Long = positionMs) {
        spanBook = book
        spanStartedAtMs = System.currentTimeMillis()
        spanStartPosMs = atMs.coerceIn(0L, book.durationMs)
        spanSpeed = settings.speed.value
        spanStreaming = asinOf(book.id)?.let { audible.downloads.all.value[it] !is Download.Done } == true ||
            (isAbsBookId(book.id) && !isAbsDownloaded(book.id))
    }

    private fun finishSpan(endPosMs: Long = positionMs) {
        val book = spanBook ?: return
        spanBook = null
        val endAtMs = System.currentTimeMillis()
        val online = spanStreaming || context.getSystemService(ConnectivityManager::class.java)?.activeNetwork != null
        places.recordListening(
            book = book,
            startAtMs = spanStartedAtMs,
            endAtMs = endAtMs,
            startPositionMs = spanStartPosMs,
            endPositionMs = endPosMs.coerceIn(0L, book.durationMs),
            streaming = spanStreaming,
            online = online,
            speed = spanSpeed,
        )
    }

    private fun watch(playing: Boolean) {
        watching?.cancel()
        sleep.setPlaying(playing)
        if (playing) {
            _now.value?.book?.let(::beginSpan)
            scheduleWatch()
        } else {
            finishSpan()
            savePlace()
        }
    }

    private fun scheduleWatch() {
        watching?.cancel()
        watching = scope.launch {
            while (true) {
                look()
                delay(untilNextLook())
            }
        }
    }

    private fun look() {
        val now = _now.value ?: return
        val chapterIndex = now.book.chapterIndexAt(positionMs)
        if (chapterIndex != now.chapterIndex) {
            if (chapterIndex == now.chapterIndex + 1 && sleep.chapterEnded()) stopForSleep()
            update()
        }
        if (sleep.leftMs() == 0L) stopForSleep()
        if (spanBook != null && System.currentTimeMillis() - spanStartedAtMs >= STATS_FLUSH_EVERY_MS) {
            finishSpan()
            beginSpan(now.book)
        }
        if (SystemClock.elapsedRealtime() - savedAt >= SAVE_EVERY_MS) savePlace(now = false)
    }

    private fun stopForSleep() {
        sleep.turnOff()
        pause()
    }

    /** Sleeps until the next save, chapter boundary, sleep timer, or stats flush instead of waking 4×/sec. */
    private fun untilNextLook(): Long {
        val now = _now.value ?: return SAVE_EVERY_MS
        val hasNextChapter = now.chapterIndex + 1 < now.book.chapters.size
        val chapterRemaining = if (hasNextChapter) (now.chapter.endMs - positionMs).takeIf { it > 0L } else null
        val sinceSave = (SystemClock.elapsedRealtime() - savedAt).coerceAtLeast(0L)
        val sinceSpan = if (spanBook != null) (System.currentTimeMillis() - spanStartedAtMs).coerceAtLeast(0L) else 0L
        return nextLookDelayMs(
            chapterRemainingMs = chapterRemaining,
            speed = settings.speed.value,
            sleepLeftMs = sleep.leftMs(),
            sinceSaveMs = sinceSave,
            sinceStatsFlushMs = sinceSpan,
        )
    }

    private inner class ExoEvents : Player.Listener {
        override fun onIsPlayingChanged(isPlaying: Boolean) = watch(isPlaying)

        override fun onPlayWhenReadyChanged(playWhenReady: Boolean, reason: Int) = update()

        override fun onPlaybackStateChanged(state: Int) {
            if (state == Player.STATE_READY) _now.value = _now.value?.copy(problem = null)
            if (state == Player.STATE_ENDED && exo.mediaItemCount > 0) {
                // Paused, the listener only moved to the end. That doesn't finish the book, here or on Audible.
                val heardToTheEnd = exo.playWhenReady
                exo.pause()
                sleep.turnOff()
                if (heardToTheEnd) _now.value?.let {
                    finishSpan(it.book.durationMs)
                    if (isAbsBookId(it.book.id)) {
                        onAbsCloseSession(it.book.id, it.book.durationMs, it.book.durationMs)
                    }
                    _ended.value = it.book
                    onFinished(it.book)
                }
            }
            update()
        }

        override fun onPlayerError(error: PlaybackException) {
            exo.pause()
            _now.value = _now.value?.copy(problem = describe(error))
        }
    }
}

private fun describe(error: PlaybackException): String = audibleProblem(error)?.inWords() ?: when {
    generateSequence<Throwable>(error) { it.cause }.any { it is HttpDataSource.HttpDataSourceException } ->
        "Couldn’t stream this book. Check your connection to the server."
    error.errorCode == PlaybackException.ERROR_CODE_IO_FILE_NOT_FOUND ||
        error.errorCode == PlaybackException.ERROR_CODE_IO_NO_PERMISSION ||
        error.errorCode == PlaybackException.ERROR_CODE_IO_UNSPECIFIED
    -> "Can't open this book's file. If it was moved, add it again."
    else -> "This phone can't play this file."
}

/** What went wrong with Audible, when that is why something couldn't be played or read. */
fun audibleProblem(error: Throwable): Problem? =
    generateSequence<Throwable>(error) { it.cause }.filterIsInstance<AudibleException>().firstOrNull()?.problem

/** Delay until the next periodic playback check: wakes right on chapter end or sleep timer, otherwise sleeps up to [SAVE_EVERY_MS]. */
internal fun nextLookDelayMs(
    chapterRemainingMs: Long?,
    speed: Float,
    sleepLeftMs: Long?,
    sinceSaveMs: Long,
    sinceStatsFlushMs: Long,
): Long {
    val safeSpeed = speed.coerceAtLeast(0.5f)
    val chapterLeft = chapterRemainingMs?.takeIf { it > 0L }?.let { (it / safeSpeed).toLong() + 1L } ?: Long.MAX_VALUE
    val untilSave = (SAVE_EVERY_MS - sinceSaveMs).coerceAtLeast(250L)
    val untilStats = (STATS_FLUSH_EVERY_MS - sinceStatsFlushMs).coerceAtLeast(1_000L)
    return minOf(untilSave, chapterLeft, sleepLeftMs ?: Long.MAX_VALUE, untilStats).coerceIn(50L, SAVE_EVERY_MS)
}

private fun renderers(context: Context, levels: SoundLevels) = object : DefaultRenderersFactory(context) {
    override fun buildAudioSink(
        context: Context,
        enableFloatOutput: Boolean,
        enableAudioOutputPlaybackParams: Boolean,
    ): AudioSink = DefaultAudioSink.Builder(context).setAudioProcessors(arrayOf(levels)).build()
}
