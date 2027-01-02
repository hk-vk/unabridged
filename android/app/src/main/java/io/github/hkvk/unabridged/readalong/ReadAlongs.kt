package io.github.hkvk.unabridged.readalong

import android.content.Context
import androidx.core.net.toUri
import androidx.media3.datasource.DefaultDataSource
import io.github.hkvk.unabridged.account.inWords
import io.github.hkvk.unabridged.audible.Audible
import io.github.hkvk.unabridged.audible.AudibleException
import io.github.hkvk.unabridged.audible.Download
import io.github.hkvk.unabridged.audiobookshelf.AbsDataSourceFactory
import io.github.hkvk.unabridged.audiobookshelf.AbsDownload
import io.github.hkvk.unabridged.audiobookshelf.AbsManager
import io.github.hkvk.unabridged.audiobookshelf.isAbsBookId
import io.github.hkvk.unabridged.audiobookshelf.parseAbsId
import io.github.hkvk.unabridged.audible.Problem
import io.github.hkvk.unabridged.audible.languageLabel
import io.github.hkvk.unabridged.book.Book
import io.github.hkvk.unabridged.playback.Playback
import io.github.hkvk.unabridged.playback.audibleProblem
import io.github.hkvk.unabridged.playback.audioExtractors
import io.github.hkvk.unabridged.readalong.engine.Choice
import io.github.hkvk.unabridged.readalong.engine.Following
import io.github.hkvk.unabridged.readalong.engine.ModelState
import io.github.hkvk.unabridged.readalong.engine.Narration
import io.github.hkvk.unabridged.readalong.engine.ReadAlongEngine
import io.github.hkvk.unabridged.readalong.engine.Rest
import io.github.hkvk.unabridged.readalong.engine.SpokenLanguage
import io.github.hkvk.unabridged.readalong.engine.TimedText
import io.github.hkvk.unabridged.readalong.engine.choose
import io.github.hkvk.unabridged.readalong.engine.isUsable
import io.github.hkvk.unabridged.readalong.engine.offered
import java.util.concurrent.atomic.AtomicLong
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.channelFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.emitAll
import kotlinx.coroutines.flow.firstOrNull
import kotlinx.coroutines.flow.flatMapLatest
import kotlinx.coroutines.flow.flow
import kotlinx.coroutines.flow.flowOn
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull

/** What read along has to show for the book in the player. */
sealed interface ReadAlongState {
    /** Audible can't send this book as it plays, so it has to be on the phone. [download] says how far that is. */
    data class NeedsBook(val download: Download?) : ReadAlongState

    /** [options] are what the listener can download for the [language], the recommended one first. */
    data class NeedsSpeech(val language: SpokenLanguage, val options: List<Choice>) : ReadAlongState

    /** Read along can't write this [language] down well enough to follow. */
    data class NotInLanguage(val language: String) : ReadAlongState

    /**
     * [note] says why no text comes where the voice is, or is null while it is being written. With [stuck] the listener
     * can have it try again.
     */
    data class Reading(val text: TimedText, val note: String?, val stuck: Boolean = false) : ReadAlongState
}

/** What shows for the moment it takes to find the text. */
val GettingReady: ReadAlongState = ReadAlongState.Reading(TimedText.Empty, "Getting ready")

private const val AUDIBLE = "audible:"
private const val LOOK_EVERY_MS = 250L

/** Long enough to go on at once after a quick look at something else. */
private const val KEEP_GOING_MS = 5_000L

/** How long to wait for Audible to say what language a book is in. */
private const val ASK_FOR_MS = 3_000L

/** Keeps the text of the book in the player ahead of the listener. */
@OptIn(ExperimentalCoroutinesApi::class)
class ReadAlongs(
    context: Context,
    private val audible: Audible,
    private val abs: AbsManager,
    private val playback: Playback,
    private val scope: CoroutineScope,
) {
    private val appContext = context.applicationContext
    val choices = ReadingChoices(context)

    // Opens files as the player does (including Audiobookshelf auth headers & cleartext guard), so times and streams agree.
    private val engine = ReadAlongEngine(
        context,
        scope,
        audioExtractors(),
        AbsDataSourceFactory(
            audible.quietDataSources(DefaultDataSource.Factory(context)),
            abs::authHeaderFor,
            abs::refreshAuthHeaderFor,
            abs::isAllowedCleartextUrl,
        ),
    )
    val models = engine.models

    private val tries = MutableStateFlow(0)
    private val _wholeBookIds = MutableStateFlow<Set<String>>(emptySet())
    val wholeBookIds: StateFlow<Set<String>> = _wholeBookIds.asStateFlow()

    private sealed interface ClearRequest {
        val seq: Long
        val bookId: String
        val language: SpokenLanguage
        val clearVocab: Boolean

        data class Chapter(
            override val seq: Long,
            override val bookId: String,
            val fromMs: Long,
            val toMs: Long,
            override val language: SpokenLanguage,
            override val clearVocab: Boolean,
        ) : ClearRequest

        data class BookAll(
            override val seq: Long,
            override val bookId: String,
            override val language: SpokenLanguage,
            override val clearVocab: Boolean,
        ) : ClearRequest
    }

    private val clearSeq = AtomicLong(0L)
    private val lastHandledClearSeq = AtomicLong(0L)
    private val pendingClear = MutableStateFlow<ClearRequest?>(null)

    /** Without a [language] it isn't known yet; [unsupportedLanguage] holds a non-blank language nothing here reads. */
    private data class Wanted(
        val book: Book,
        val streamed: Boolean,
        val language: SpokenLanguage?,
        val tries: Int,
        val nameEnrichment: NameEnrichment = NameEnrichment.Online,
        val wholeBook: Boolean = false,
        val clearSeq: Long = 0L,
        val unsupportedLanguage: String? = null,
    )

    /**
     * Collect this only while the listener looks at the text. Nobody collecting stops all the work and frees the speech
     * model. What was written stays on the phone.
     */
    val state: StateFlow<ReadAlongState> = combine(
        playback.now.map { it?.book }.distinctUntilChanged(),
        audible.downloads.all,
        combine(abs.downloads, abs.books) { d, b -> d to b },
        combine(choices.languages, choices.nameEnrichment) { l, e -> l to e },
        combine(tries, _wholeBookIds, pendingClear) { t, w, c -> Triple(t, w, c?.seq ?: 0L) },
    ) { book, downloads, (absDownloads, absBooks), (languages, nameEnrichment), (tries, wholeBooks, clearSeq) ->
        if (book == null) return@combine null
        val isAudible = book.id.startsWith(AUDIBLE)
        val isAbs = isAbsBookId(book.id)
        val absRef = if (isAbs) parseAbsId(book.id) else null
        val absItemId = absRef?.itemId
        val streamed = (isAudible && downloads[book.id.removePrefix(AUDIBLE)] !is Download.Done) ||
            (isAbs && absDownloads[absRef?.downloadKey] !is AbsDownload.Done)
        val wholeBook = book.id in wholeBooks && !streamed
        val chosen = languages[book.id]
        if (chosen != null) {
            return@combine Wanted(book, streamed, chosen, tries, nameEnrichment, wholeBook, clearSeq)
        }
        if (isAbs) {
            val rawLang = absItemId?.let { id -> absBooks?.find { it.itemId == id }?.language }?.trim().orEmpty()
            if (rawLang.isEmpty()) {
                return@combine Wanted(book, streamed, SpokenLanguage.English, tries, nameEnrichment, wholeBook, clearSeq)
            }
            val matched = SpokenLanguage.named(rawLang)
            return@combine if (matched != null) {
                Wanted(book, streamed, matched, tries, nameEnrichment, wholeBook, clearSeq)
            } else {
                Wanted(book, streamed, null, tries, nameEnrichment, wholeBook, clearSeq, unsupportedLanguage = languageLabel(rawLang))
            }
        }
        Wanted(book, streamed, SpokenLanguage.English.takeIf { !isAudible }, tries, nameEnrichment, wholeBook, clearSeq)
    }.distinctUntilChanged().flatMapLatest { wanted ->
        flow {
            if (wanted == null) {
                emit(GettingReady)
                return@flow
            }
            val clear = pendingClear.value
            if (clear != null && clear.bookId == wanted.book.id && lastHandledClearSeq.get() < clear.seq) {
                when (clear) {
                    is ClearRequest.Chapter -> engine.clearRange(clear.bookId, clear.fromMs, clear.toMs)
                    is ClearRequest.BookAll -> engine.forget(clear.bookId)
                }
                if (clear.clearVocab) {
                    withContext(Dispatchers.IO) { BookVocabulary.clearCache(appContext, clear.bookId, clear.language) }
                }
                lastHandledClearSeq.set(clear.seq)
            }
            when {
                wanted.unsupportedLanguage != null -> emit(ReadAlongState.NotInLanguage(wanted.unsupportedLanguage))
                wanted.language == null -> emitAll(inItsLanguage(wanted))
                else -> emitAll(readOnceReady(wanted, wanted.language))
            }
        }
    }.stateIn(scope, SharingStarted.WhileSubscribed(KEEP_GOING_MS, replayExpirationMillis = 0), GettingReady)

    /** Starts over only when another model is to read, and not with each step of a download or in-place update. */
    private fun readOnceReady(wanted: Wanted, language: SpokenLanguage): Flow<ReadAlongState> {
        val choices = models.choices(language)
        return choices.map { now -> choose(now).takeIf { it.state.isUsable }?.model }.distinctUntilChanged().flatMapLatest { model ->
            if (model != null) read(wanted, language) else readSaved(wanted, language, choices.map { ReadAlongState.NeedsSpeech(language, offered(it)) })
        }
    }

    /** Shows what was written before where the voice is, and [otherwise] everywhere else. */
    private fun readSaved(wanted: Wanted, language: SpokenLanguage, otherwise: Flow<ReadAlongState>): Flow<ReadAlongState> = flow {
        val initialVocab = BookVocabulary.cachedTerms(appContext, wanted.book, language, wanted.nameEnrichment)
        val raw = engine.saved(narrationOf(wanted, language, initialVocab))
        val vocabFlow = flow {
            emit(initialVocab)
            BookVocabulary.enrichOnlineIfNeeded(appContext, wanted.book, language, wanted.nameEnrichment)
                ?.takeIf { it != initialVocab }
                ?.let { emit(it) }
        }
        val alignedText = vocabFlow
            .map { vocab -> BookVocabulary.align(raw, vocab, language) }
            .flowOn(Dispatchers.Default)
        val covered = flow {
            while (true) {
                emit(raw.covers(withContext(Dispatchers.Main.immediate) { playback.positionMs }))
                delay(LOOK_EVERY_MS)
            }
        }.distinctUntilChanged()
        emitAll(
            combine(alignedText, covered, otherwise) { text, isCovered, other ->
                if (isCovered) ReadAlongState.Reading(text, note = null) else other
            },
        )
    }.distinctUntilChanged()

    private fun narrationOf(wanted: Wanted, language: SpokenLanguage, vocabulary: List<String> = emptyList()) = with(wanted.book) {
        Narration(
            id,
            language,
            parts.map { Narration.Part(it.uri.toUri(), it.lengthMs) },
            chapters.map { it.startMs },
            wanted.streamed,
            vocabulary,
            transcribeWholeBook = wanted.wholeBook,
        )
    }

    /** Goes by the language Audible gives the book, and by English when it can't be asked. */
    private fun inItsLanguage(wanted: Wanted): Flow<ReadAlongState> = flow {
        emit(GettingReady)
        val name = try {
            withTimeoutOrNull(ASK_FOR_MS) { 
                // The first answer may be the library's own record, which has no language.
                audible.catalogue.details(wanted.book.id.removePrefix(AUDIBLE)).firstOrNull { it.language != null }?.language
            }
        } catch (_: AudibleException) {
            null
        }
        val language = SpokenLanguage.named(name.orEmpty())
        when {
            name == null -> emitAll(readOnceReady(wanted, SpokenLanguage.English))
            language != null -> choices.setLanguage(wanted.book.id, language)
            else -> emit(ReadAlongState.NotInLanguage(languageLabel(name)))
        }
    }

    fun downloadBook() {
        val id = playback.now.value?.book?.id ?: return
        if (isAbsBookId(id)) {
            parseAbsId(id)?.let { abs.download(it.itemId, it.episodeId) }
            return
        }
        audible.library.findById(id)?.let {
            if (it.parentAsin != null) audible.library.keepEpisode(it)
            audible.downloads.start(it)
        }
    }

    fun tryAgain() = tries.update { it + 1 }

    private fun resolvedLanguage(book: Book): SpokenLanguage {
        choices.languages.value[book.id]?.let { return it }
        if (isAbsBookId(book.id)) {
            val itemId = parseAbsId(book.id)?.itemId
            val raw = itemId?.let { id -> abs.books.value?.find { it.itemId == id }?.language }?.trim().orEmpty()
            if (raw.isNotEmpty()) {
                SpokenLanguage.named(raw)?.let { return it }
            }
        }
        return SpokenLanguage.English
    }

    private fun isStreamedBook(book: Book): Boolean {
        val isAudible = book.id.startsWith(AUDIBLE)
        if (isAudible) return audible.downloads.all.value[book.id.removePrefix(AUDIBLE)] !is Download.Done
        if (isAbsBookId(book.id)) {
            val key = parseAbsId(book.id)?.downloadKey
            return abs.downloads.value[key] !is AbsDownload.Done
        }
        return false
    }

    /** Whether the current book already has its entire audio duration transcribed. */
    fun isWholeBookTranscribed(book: Book, current: ReadAlongState = state.value): Boolean {
        val text = (current as? ReadAlongState.Reading)?.text ?: return false
        return book.durationMs > 0L && text.heardUntil(0L) >= book.durationMs - 2_000L
    }

    /** Clears only the current chapter's saved transcript and re-transcribes from playhead. */
    fun retranscribeChapter() {
        val now = playback.now.value ?: return
        val book = now.book
        val posMs = playback.positionMs.coerceAtLeast(0L)
        val chapter = book.chapters.getOrNull(now.chapterIndex)
        val fromMs = chapter?.startMs ?: ((posMs / 600_000L) * 600_000L)
        val toMs = chapter?.endMs ?: minOf(fromMs + 600_000L, book.durationMs.coerceAtLeast(fromMs + 1_000L))
        val language = resolvedLanguage(book)
        val clearVocab = choices.nameEnrichment.value == NameEnrichment.Online
        engine.markStale(book.id)
        pendingClear.value = ClearRequest.Chapter(
            seq = clearSeq.incrementAndGet(),
            bookId = book.id,
            fromMs = fromMs,
            toMs = toMs,
            language = language,
            clearVocab = clearVocab,
        )
    }

    /**
     * Expands transcription smartly across the whole book from the current playhead.
     * Skips already-transcribed stretches unless the whole book is already transcribed,
     * in which case it clears and re-transcribes from the playhead (preserving language).
     * No-op for streamed books so saved transcripts are never wiped when whole-book mode can't run.
     */
    fun transcribeWholeBook() {
        val book = playback.now.value?.book ?: return
        if (isStreamedBook(book)) return
        val allDone = isWholeBookTranscribed(book)
        val language = resolvedLanguage(book)
        val clearVocab = choices.nameEnrichment.value == NameEnrichment.Online
        _wholeBookIds.update { it + book.id }
        if (allDone) {
            engine.markStale(book.id)
            pendingClear.value = ClearRequest.BookAll(
                seq = clearSeq.incrementAndGet(),
                bookId = book.id,
                language = language,
                clearVocab = clearVocab,
            )
        } else {
            if (clearVocab) {
                scope.launch(Dispatchers.IO) { BookVocabulary.clearCache(appContext, book.id, language) }
            }
            tries.update { it + 1 }
        }
    }

    /** Stops background whole-book transcription and returns to normal lookahead. */
    fun stopWholeBook(bookId: String) {
        _wholeBookIds.update { it - bookId }
    }

    /** Deletes what was written of a book. */
    fun forget(bookId: String) {
        _wholeBookIds.update { it - bookId }
        choices.forget(bookId)
        scope.launch { engine.forget(bookId) }
    }

    private fun read(wanted: Wanted, language: SpokenLanguage): Flow<ReadAlongState> = channelFlow {
        val (book, streamed) = wanted
        // Start immediately with local + cached terms (zero network block); enrich in parallel
        // without cancelling `engine.follow` or unloading the speech model.
        val initialVocab = BookVocabulary.cachedTerms(appContext, book, language, wanted.nameEnrichment)
        val vocabFlow = MutableStateFlow(initialVocab)
        launch {
            BookVocabulary.enrichOnlineIfNeeded(appContext, book, language, wanted.nameEnrichment)
                ?.takeIf { it != initialVocab }
                ?.let { vocabFlow.value = it }
        }
        // Opening a stream costs data, so that waits until the listener plays the book.
        var played = !streamed
        val needsPhone = flow {
            while (true) {
                if (playback.now.value?.playing == true) played = true
                emit(!played || playback.isFilling)
                delay(LOOK_EVERY_MS)
            }
        }.flowOn(Dispatchers.Main.immediate)
        // Run incremental phonetic alignment off the main thread (O(new lines) per piece).
        var lastVocab = initialVocab
        var aligner = BookVocabulary.aligner(initialVocab, language)
        val following = engine.follow(narrationOf(wanted, language, initialVocab), needsPhone, vocabFlow) {
            withContext(Dispatchers.Main.immediate) { playback.positionMs }
        }
        val alignedFollowing = combine(following, vocabFlow) { now, vocab ->
            if (vocab !== lastVocab) {
                lastVocab = vocab
                aligner = BookVocabulary.aligner(vocab, language)
            }
            val aligned = aligner.align(now.text)
            if (wanted.wholeBook && book.durationMs > 0L && aligned.heardUntil(0L) >= book.durationMs - 2_000L) {
                _wholeBookIds.update { it - book.id }
            }
            now to aligned
        }.flowOn(Dispatchers.Default)
        combine(
            alignedFollowing,
            playback.now.map { it?.playing == true }.distinctUntilChanged(),
            audible.downloads.all,
        ) { (now, aligned), playing, downloads ->
            val problem = now.problem?.let(::audibleProblem)
            if (streamed && aligned.lines.isEmpty() && (problem == Problem.NotAvailable || problem == Problem.Other)) {
                ReadAlongState.NeedsBook(downloads[book.id.removePrefix(AUDIBLE)])
            } else {
                val note = noteOn(now, waitsForPlay = !played && !playing)
                ReadAlongState.Reading(aligned, note, now.problem != null)
            }
        }.distinctUntilChanged().collect { send(it) }
    }
}

/** Why no text comes, unless it is on its way. */
private fun noteOn(now: Following, waitsForPlay: Boolean): String? {
    val problem = now.problem
    return when {
        problem != null -> when (val audible = audibleProblem(problem)) {
            Problem.Offline -> "You’re offline"
            null -> "Couldn’t read this part of the book"
            else -> audible.inWords()
        }
        now.rest == Rest.LowBattery -> "Paused to save battery"
        now.rest == Rest.TooHot -> "Paused until your phone cools down"
        now.rest == Rest.LowMemory -> "Read along needs more free memory than your phone has now. Your book keeps playing."
        waitsForPlay -> "Press play to see the words"
        else -> null
    }
}
