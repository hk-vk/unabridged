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
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.Executors
import java.util.concurrent.atomic.AtomicLong
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.asCoroutineDispatcher
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.StateFlow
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
    private val phone = Phone(context)
    val models = SpeechModels(File(context.noBackupFilesDir, "speech"), scope, smallPhone = phone.isSmall)

    private val folder = File(context.filesDir, "readalong")
    private val clearGenerations = ConcurrentHashMap<String, AtomicLong>()

    private fun genOf(id: String) = clearGenerations.computeIfAbsent(id) { AtomicLong(0L) }

    /** Marks any in-flight transcription for [id] stale so it cannot write back over a pending clear. */
    fun markStale(id: String) {
        genOf(id).incrementAndGet()
    }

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
    fun follow(
        narration: Narration,
        needsPhone: Flow<Boolean>,
        vocabulary: StateFlow<List<String>>? = null,
        place: suspend () -> Long,
    ): Flow<Following> = flow {
        val generation = genOf(narration.id).get()
        Work(narration, vocabulary).use { work ->
            val saved = savedText(narration, work.model)
            val lengths = narration.parts.map { it.lengthMs }
            // Streaming only fetches what will be played.
            val chapterStarts = if (narration.streamed) emptyList() else narration.chapterStarts
            val rest = {
                phone.rest()
                    ?: Rest.LowMemory.takeIf { phone.isLowMemory || (!work.holdsModel && !phone.hasRoomFor(work.model)) }
            }
            val longestMs = if (phone.isSmall && work.model == SpeechModel.English) SHORT_PIECE_MS else PIECE_MS
            emitAll(
                keepAhead(
                    saved, lengths, chapterStarts, rest, { phone.ahead(narration.streamed) }, place, needsPhone, work,
                    Dispatchers.Default, longestMs = longestMs,
                    wholeBook = narration.transcribeWholeBook && !narration.streamed,
                    isStale = { genOf(narration.id).get() != generation },
                ),
            )
        }
    }.distinctUntilChanged().flowOn(worker)

    /** The text written before. It takes no model to read. */
    suspend fun saved(narration: Narration): TimedText = withContext(worker) { TimedText.ofBroken(savedText(narration, models.chosen(narration.language)).readBroken()) }

    /** The text [model] wrote, or goes on with what another one wrote of the same recording. */
    private fun savedText(narration: Narration, model: SpeechModel): SavedText {
        val others = narration.language.models - model
        val kinds = (listOf(model) + others).map { "${narration.language}-${it.id}" }
        return SavedText.of(folderOf(narration.id), kinds, narration.lengthMs)
    }

    /** Clears only the saved transcript pieces overlapping `[fromMs, toMs)` for [id]. */
    suspend fun clearRange(id: String, fromMs: Long, toMs: Long) {
        markStale(id)
        withContext(worker) {
            folderOf(id).listFiles { f -> f.isFile && f.name.endsWith(".jsonl") }
                .orEmpty()
                .forEach { file -> SavedText(file).clearRange(fromMs, toMs) }
        }
    }

    /** Deletes what was written of a book. */
    suspend fun forget(id: String) {
        markStale(id)
        withContext(worker) { folderOf(id).deleteRecursively() }
    }

    private fun folderOf(id: String) = File(folder, UUID.nameUUIDFromBytes(id.encodeToByteArray()).toString())

    /** What is held in memory while there is something to do. */
    private inner class Work(
        private val narration: Narration,
        private val vocabulary: StateFlow<List<String>>?,
    ) : Scribe, Closeable {
        /** It stays the same for as long as it is followed: a new choice starts anew. */
        val model = models.chosen(narration.language)
        private var transcriber: Transcriber? = null
        private var reader: AudioReader? = null
        private var readerPart = -1

        val holdsModel: Boolean get() = transcriber != null

        override suspend fun write(next: NextPiece): Piece {
            val heard = read(next)
            val used = if (next.open) quietestEnd(heard) else heard.size
            val toMs = if (used < heard.size) next.fromMs + used * 1000L / SPEECH_RATE else next.toMs
            if (used < SHORTEST || isSilent(heard, used)) return Piece(next.fromMs, toMs, emptyList())
            val transcriber = transcriber ?: Transcriber.open(model, models.file(model), THREADS).also { transcriber = it }
            val rawVocab = vocabulary?.value ?: narration.vocabulary
            val vocab = if (model == SpeechModel.OtherLanguages) filterWhisperVocabulary(rawVocab) else rawVocab
            val transcript = transcriber.transcribe(heard, narration.language, used, vocab)
            return Piece(next.fromMs, toMs, transcript.wordsAt(next.fromMs), timesWords = transcript.words.isNotEmpty())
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

        private val WHISPER_LEADING_GLUE = setOf("the", "a", "an", "of", "in", "on", "to", "for", "from", "at", "by", "with")
        private const val MAX_WHISPER_TERMS = 24

        /** Keeps Whisper's initial prompt short and free of common title phrases / Audible intro hints. */
        private fun filterWhisperVocabulary(terms: List<String>): List<String> =
            terms.asSequence()
                .map { it.trim() }
                .filter { term ->
                    if (term.isEmpty() || term.equals("Audible", ignoreCase = true)) return@filter false
                    val words = term.split(Regex("\\s+")).filter { it.isNotEmpty() }
                    if (words.isEmpty() || words.size > 3) return@filter false
                    if (words.size >= 2 && words[0].lowercase() in WHISPER_LEADING_GLUE) return@filter false
                    true
                }
                .take(MAX_WHISPER_TERMS)
                .toList()
    }
}
