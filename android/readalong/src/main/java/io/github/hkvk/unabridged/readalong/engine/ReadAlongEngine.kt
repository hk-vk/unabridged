package io.github.hkvk.unabridged.readalong.engine

import android.content.Context
import android.os.Process
import androidx.media3.common.util.UnstableApi
import androidx.media3.datasource.DataSource
import androidx.media3.extractor.ExtractorsFactory
import java.io.Closeable
import java.io.File
import java.io.IOException
import java.util.UUID
import java.util.concurrent.Executors
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.asCoroutineDispatcher
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.emitAll
import kotlinx.coroutines.flow.flow
import kotlinx.coroutines.flow.flowOn
import kotlinx.coroutines.runInterruptible
import kotlinx.coroutines.withContext

/**
 * Writes down what a narrator says, on the phone, a little ahead of the listener. The [extractors] should be the
 * player's, and [sources] should open what it plays.
 */
@UnstableApi
class ReadAlongEngine(
    context: Context,
    scope: CoroutineScope,
    private val extractors: ExtractorsFactory,
    private val sources: DataSource.Factory,
) {
    val models = SpeechModels(File(context.noBackupFilesDir, "speech"), scope)

    private val folder = File(context.filesDir, "readalong")
    private val phone = Phone(context)

    /** Dedicated low-priority thread so Whisper/decode never leak low priority into Dispatchers.IO. */
    private val worker = Executors.newSingleThreadExecutor { task ->
        Thread({
            Process.setThreadPriority(LOW)
            task.run()
        }, "readalong-worker").apply { isDaemon = true }
    }.asCoroutineDispatcher()

    /**
     * Gives the text saved before, then keeps it ahead of [place] for as long as it is collected. Needs the model of
     * the narration's language. Stops whatever it is doing while the player [needsPhone].
     */
    fun follow(narration: Narration, needsPhone: Flow<Boolean>, place: suspend () -> Long): Flow<Following> = flow {
        Work(narration).use { work ->
            val saved = savedText(narration)
            val lengths = narration.parts.map { it.lengthMs }
            // Streaming only fetches what will be played.
            val chapterStarts = if (narration.streamed) emptyList() else narration.chapterStarts
            val rest = {
                phone.rest()
                    ?: Rest.LowMemory.takeIf { phone.isLowMemory || (!work.holdsModel && !phone.hasRoomForModel()) }
            }
            val longestMs = if (phone.isSmall && narration.language.model == SpeechModel.English) SHORT_PIECE_MS else PIECE_MS
            emitAll(
                keepAhead(
                    saved, lengths, chapterStarts, rest, { phone.ahead(narration.streamed) }, place, needsPhone, work,
                    Dispatchers.Default, longestMs = longestMs,
                ),
            )
        }
    }.distinctUntilChanged().flowOn(worker)

    /** The text written before. It takes no model to read. */
    suspend fun saved(narration: Narration): TimedText = withContext(worker) { TimedText.ofBroken(savedText(narration).readBroken()) }

    private fun savedText(narration: Narration) =
        SavedText.of(folderOf(narration.id), "${narration.language}-${narration.language.model.id}", narration.lengthMs)

    /** Deletes what was written of a book. */
    suspend fun forget(id: String) {
        withContext(worker) { folderOf(id).deleteRecursively() }
    }

    private fun folderOf(id: String) = File(folder, UUID.nameUUIDFromBytes(id.encodeToByteArray()).toString())

    /** What is held in memory while there is something to do. */
    private inner class Work(private val narration: Narration) : Scribe, Closeable {
        private var transcriber: Transcriber? = null
        private var reader: AudioReader? = null
        private var readerPart = -1

        val holdsModel: Boolean get() = transcriber != null

        override suspend fun write(next: NextPiece): Piece {
            val heard = read(next)
            val used = if (next.open) quietestEnd(heard) else heard.size
            val toMs = if (used < heard.size) next.fromMs + used * 1000L / SPEECH_RATE else next.toMs
            if (used < SHORTEST || isSilent(heard, used)) return Piece(next.fromMs, toMs, emptyList())
            val transcriber = transcriber ?: Transcriber.open(models.file(narration.language.model), THREADS).also { transcriber = it }
            val transcript = transcriber.transcribe(heard, narration.language, used)
            return Piece(next.fromMs, toMs, transcript.wordsAt(next.fromMs))
        }

        /** The model takes the most memory. An open book stays open, as finding the way around it again costs more. */
        override fun pause() {
            reader?.freeBuffer()
            transcriber?.close()
            transcriber = null
        }

        /** Interrupted when it is no longer wanted, as it may be waiting for the network. */
        private suspend fun read(next: NextPiece): FloatArray = try {
            runInterruptible { readerOf(next.part).read(next.fromMs - next.partStartMs, next.toMs - next.partStartMs) }
        } catch (error: IOException) {
            reader?.close()
            reader = null
            currentCoroutineContext().ensureActive()
            throw error
        }

        private fun readerOf(part: Int): AudioReader {
            reader?.let { if (readerPart == part) return it }
            reader?.close()
            reader = null
            return AudioReader(extractors, sources, narration.parts[part].uri).also {
                reader = it
                readerPart = part
            }
        }

        override fun close() {
            reader?.close()
            reader = null
            pause()
        }
    }

    private companion object {
        /** Android background priority so transcription favours efficiency cores and avoids thermal spikes. */
        const val LOW = Process.THREAD_PRIORITY_BACKGROUND

        /** More made a stream stall. */
        const val THREADS = 2
        const val SHORTEST = SPEECH_RATE / 2
    }
}
