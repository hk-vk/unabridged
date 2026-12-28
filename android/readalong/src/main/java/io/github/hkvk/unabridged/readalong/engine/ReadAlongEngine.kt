package io.github.hkvk.unabridged.readalong.engine

import android.content.Context
import android.os.Process
import androidx.media3.inspector.MediaExtractorCompat
import java.io.Closeable
import java.io.File
import java.io.IOException
import java.util.UUID
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.flow
import kotlinx.coroutines.flow.flowOn
import kotlinx.coroutines.withContext

/** The text so far. [rest] says why it isn't growing, unless there is enough of it already. */
data class Following(val text: TimedText, val rest: Rest?)

/** Writes down what a narrator says, on the phone, a little ahead of the listener. Stops while the player [isBuffering]. */
class ReadAlongEngine(
    context: Context,
    scope: CoroutineScope,
    private val isBuffering: Flow<Boolean>,
    private val newExtractor: () -> MediaExtractorCompat,
) {
    val models = SpeechModels(File(context.noBackupFilesDir, "speech"), scope)

    private val folder = File(context.filesDir, "readalong")
    private val phone = Phone(context)

    /** Two books at once would only slow each other down. */
    private val worker = Dispatchers.IO.limitedParallelism(1)

    /**
     * Gives the text saved before, then keeps it ahead of [place] for as long as it is collected. Needs the model of
     * the narration's language. Fails with an [IOException] when the audio or the model can't be read.
     */
    fun follow(narration: Narration, place: suspend () -> Long): Flow<Following> = flow {
        val saved = SavedText(File(folderOf(narration.id), "${narration.language}-${narration.language.model.id}-${narration.lengthMs}.jsonl"))
        val pieces = saved.read().toMutableList()
        var text = TimedText.of(pieces)
        var filling = true
        Work(narration).use { work ->
            while (true) {
                val rest = phone.rest()
                val next = if (rest != null) null else {
                    val at = place()
                    val ready = text.heardUntil(at) - at
                    val ahead = if (phone.charging) Ahead.Charging else Ahead.OnBattery
                    if (ready >= ahead.wantedMs) filling = false
                    if (ready < ahead.refillBelowMs) filling = true
                    if (filling) nextPiece(text, at, narration.parts.map { it.lengthMs }) else null
                }
                emit(Following(text, rest))
                if (next == null) {
                    work.close()
                    delay(LOOK_EVERY_MS)
                } else {
                    val piece = givingWay(isBuffering) { quietly { work.transcribe(next) } } ?: continue
                    saved.add(piece)
                    pieces += piece
                    text = TimedText.of(pieces)
                }
            }
        }
    }.distinctUntilChanged().flowOn(worker)

    /** Deletes what was written of a book. */
    suspend fun forget(id: String) {
        withContext(worker) { folderOf(id).deleteRecursively() }
    }

    private fun folderOf(id: String) = File(folder, UUID.nameUUIDFromBytes(id.encodeToByteArray()).toString())

    /** What is held in memory while there is something to do. */
    private inner class Work(private val narration: Narration) : Closeable {
        private var transcriber: Transcriber? = null
        private var reader: AudioReader? = null
        private var readerPart = -1

        suspend fun transcribe(next: NextPiece): Piece {
            val heard = readerOf(next.part).read(next.fromMs - next.partStartMs, next.toMs - next.partStartMs)
            val samples = if (next.open) heard.copyOf(quietestEnd(heard)) else heard
            val toMs = if (samples.size < heard.size) next.fromMs + samples.size * 1000L / SPEECH_RATE else next.toMs
            if (samples.size < SHORTEST || isSilent(samples)) return Piece(next.fromMs, toMs, emptyList())
            val transcriber = transcriber ?: Transcriber.open(models.file(narration.language.model), THREADS).also { transcriber = it }
            val transcript = transcriber.transcribe(samples, narration.language)
            return Piece(next.fromMs, toMs, transcript.wordsAt(next.fromMs))
        }

        private fun readerOf(part: Int): AudioReader {
            reader?.let { if (readerPart == part) return it }
            reader?.close()
            reader = null
            return AudioReader(newExtractor(), narration.parts[part].uri).also {
                reader = it
                readerPart = part
            }
        }

        override fun close() {
            reader?.close()
            reader = null
            transcriber?.close()
            transcriber = null
        }
    }

    /** Lets playback and the screen go first. The model's own threads take this priority over. */
    private inline fun <T> quietly(work: () -> T): T {
        val thread = Process.myTid()
        val usual = Process.getThreadPriority(thread)
        Process.setThreadPriority(thread, LOW)
        try {
            return work()
        } finally {
            Process.setThreadPriority(thread, usual)
        }
    }

    private companion object {
        const val LOOK_EVERY_MS = 1_000L

        /** The lowest that isn't confined to the slowest cores. */
        const val LOW = Process.THREAD_PRIORITY_BACKGROUND - 1

        /** More made a stream stall. */
        const val THREADS = 2
        const val SHORTEST = SPEECH_RATE / 2
    }
}
