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
import io.github.hkvk.unabridged.readalong.engine.Following
import io.github.hkvk.unabridged.readalong.engine.ModelState
import io.github.hkvk.unabridged.readalong.engine.Narration
import io.github.hkvk.unabridged.readalong.engine.ReadAlongEngine
import io.github.hkvk.unabridged.readalong.engine.Rest
import io.github.hkvk.unabridged.readalong.engine.SpokenLanguage
import io.github.hkvk.unabridged.readalong.engine.TimedText
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.emitAll
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.firstOrNull
import kotlinx.coroutines.flow.flatMapLatest
import kotlinx.coroutines.flow.flow
import kotlinx.coroutines.flow.flowOf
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

    data class NeedsSpeech(val language: SpokenLanguage, val state: ModelState) : ReadAlongState

    /** Read along can't write this [language] down well enough to follow. */
    data class NotInLanguage(val language: String) : ReadAlongState

    /**
     * [note] says why no text comes where the voice is, or is null while it is being written. With [stuck] the listener
     * can have it try again. [timesWords] when each word has its own moment, and not only the line.
     */
    data class Reading(val text: TimedText, val note: String?, val stuck: Boolean = false, val timesWords: Boolean = false) : ReadAlongState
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

    /** Without a [language] it isn't known yet; [unsupportedLanguage] holds a non-blank language not supported by Whisper. */
    private data class Wanted(
        val book: Book,
        val streamed: Boolean,
        val language: SpokenLanguage?,
        val tries: Int,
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
        choices.languages,
        tries,
    ) { book, downloads, (absDownloads, absBooks), languages, tries ->
        if (book == null) return@combine null
        val isAudible = book.id.startsWith(AUDIBLE)
        val isAbs = isAbsBookId(book.id)
        val absRef = if (isAbs) parseAbsId(book.id) else null
        val absItemId = absRef?.itemId
        val streamed = (isAudible && downloads[book.id.removePrefix(AUDIBLE)] !is Download.Done) ||
            (isAbs && absDownloads[absRef?.downloadKey] !is AbsDownload.Done)
        val chosen = languages[book.id]
        if (chosen != null) {
            return@combine Wanted(book, streamed, chosen, tries)
        }
        if (isAbs) {
            val rawLang = absItemId?.let { id -> absBooks?.find { it.itemId == id }?.language }?.trim().orEmpty()
            if (rawLang.isEmpty()) {
                return@combine Wanted(book, streamed, SpokenLanguage.English, tries)
            }
            val matched = matchSpokenLanguage(rawLang)
            return@combine if (matched != null) {
                Wanted(book, streamed, matched, tries)
            } else {
                Wanted(book, streamed, null, tries, unsupportedLanguage = languageLabel(rawLang))
            }
        }
        Wanted(book, streamed, SpokenLanguage.English.takeIf { !isAudible }, tries)
    }.distinctUntilChanged().flatMapLatest { wanted ->
        when {
            wanted == null -> flowOf(GettingReady)
            wanted.unsupportedLanguage != null -> flowOf(ReadAlongState.NotInLanguage(wanted.unsupportedLanguage))
            wanted.language == null -> inItsLanguage(wanted)
            else -> readOnceReady(wanted, wanted.language)
        }
    }.stateIn(scope, SharingStarted.WhileSubscribed(KEEP_GOING_MS, replayExpirationMillis = 0), GettingReady)

    private fun readOnceReady(wanted: Wanted, language: SpokenLanguage) = models.state(language.model).flatMapLatest { model ->
        if (model == ModelState.Ready) read(wanted, language) else readSaved(wanted, language, ReadAlongState.NeedsSpeech(language, model))
    }

    /** Shows what was written before where the voice is, and [otherwise] everywhere else. */
    private fun readSaved(wanted: Wanted, language: SpokenLanguage, otherwise: ReadAlongState): Flow<ReadAlongState> = flow {
        val text = engine.saved(narrationOf(wanted, language))
        val reading = ReadAlongState.Reading(text, note = null, timesWords = language == SpokenLanguage.English)
        while (true) {
            emit(if (text.covers(withContext(Dispatchers.Main.immediate) { playback.positionMs })) reading else otherwise)
            delay(LOOK_EVERY_MS)
        }
    }.distinctUntilChanged()

    private fun narrationOf(wanted: Wanted, language: SpokenLanguage) = with(wanted.book) {
        Narration(id, language, parts.map { Narration.Part(it.uri.toUri(), it.lengthMs) }, chapters.map { it.startMs }, wanted.streamed)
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
        val language = SpokenLanguage.entries.find { name.orEmpty().contains(it.name, ignoreCase = true) }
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

    /** Deletes what was written of a book. */
    fun forget(bookId: String) {
        choices.forget(bookId)
        scope.launch { engine.forget(bookId) }
    }

    private fun read(wanted: Wanted, language: SpokenLanguage): Flow<ReadAlongState> {
        val (book, streamed) = wanted
        // Opening a stream costs data, so that waits until the listener plays the book.
        var played = !streamed
        val needsPhone = flow {
            while (true) {
                if (playback.now.value?.playing == true) played = true
                emit(!played || playback.isFilling)
                delay(LOOK_EVERY_MS)
            }
        }.flowOn(Dispatchers.Main.immediate)
        val following = engine.follow(narrationOf(wanted, language), needsPhone) { withContext(Dispatchers.Main.immediate) { playback.positionMs } }
        return combine(following, playback.now.map { it?.playing == true }.distinctUntilChanged(), audible.downloads.all) { now, playing, downloads ->
            val problem = now.problem?.let(::audibleProblem)
            if (streamed && now.text.lines.isEmpty() && (problem == Problem.NotAvailable || problem == Problem.Other)) {
                ReadAlongState.NeedsBook(downloads[book.id.removePrefix(AUDIBLE)])
            } else {
                val note = noteOn(now, waitsForPlay = !played && !playing)
                ReadAlongState.Reading(now.text, note, now.problem != null, timesWords = language == SpokenLanguage.English)
            }
        }.distinctUntilChanged()
    }
}

/** Matches a language name, ISO 639-1/639-2 code, or BCP-47 tag (e.g. `"en"`, `"en-GB"`, `"deu"`, `"German"`) to [SpokenLanguage]. */
private fun matchSpokenLanguage(raw: String): SpokenLanguage? {
    val normalized = raw.trim().lowercase().replace('_', '-')
    if (normalized.isEmpty()) return null
    val primary = normalized.substringBefore('-')
    val iso2 = when (primary) {
        "eng" -> "en"
        "cat" -> "ca"
        "zho", "chi", "cmn" -> "zh"
        "nld", "dut" -> "nl"
        "fra", "fre" -> "fr"
        "deu", "ger" -> "de"
        "ita" -> "it"
        "jpn" -> "ja"
        "kor" -> "ko"
        "pol" -> "pl"
        "por" -> "pt"
        "rus" -> "ru"
        "spa" -> "es"
        "swe" -> "sv"
        "tur" -> "tr"
        "ukr" -> "uk"
        else -> primary
    }
    return SpokenLanguage.entries.find {
        it.code.equals(iso2, ignoreCase = true) || normalized.contains(it.name, ignoreCase = true)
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
