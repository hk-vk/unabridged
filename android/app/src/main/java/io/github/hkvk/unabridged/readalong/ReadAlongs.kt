package io.github.hkvk.unabridged.readalong

import android.content.Context
import androidx.core.net.toUri
import androidx.media3.datasource.DefaultDataSource
import androidx.media3.inspector.MediaExtractorCompat
import io.github.hkvk.unabridged.audible.Audible
import io.github.hkvk.unabridged.audible.Download
import io.github.hkvk.unabridged.book.Book
import io.github.hkvk.unabridged.playback.Playback
import io.github.hkvk.unabridged.playback.audioExtractors
import io.github.hkvk.unabridged.readalong.engine.ModelState
import io.github.hkvk.unabridged.readalong.engine.Narration
import io.github.hkvk.unabridged.readalong.engine.ReadAlongEngine
import io.github.hkvk.unabridged.readalong.engine.Rest
import io.github.hkvk.unabridged.readalong.engine.SpokenLanguage
import io.github.hkvk.unabridged.readalong.engine.TimedText
import java.io.IOException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.catch
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.flatMapLatest
import kotlinx.coroutines.flow.flowOf
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/** What read along has to show for the book in the player. */
sealed interface ReadAlongState {
    /** An Audible book that is only streamed. [download] says how far it is on its way here. */
    data class NeedsBook(val download: Download?) : ReadAlongState

    data class NeedsSpeech(val language: SpokenLanguage, val state: ModelState) : ReadAlongState

    /** [rest] says why the text isn't growing, unless there is enough of it already. */
    data class Reading(val text: TimedText, val rest: Rest?) : ReadAlongState

    data object Failed : ReadAlongState
}

private const val AUDIBLE = "audible:"

/** Keeps the text of the book in the player ahead of the listener. */
@OptIn(ExperimentalCoroutinesApi::class)
class ReadAlongs(context: Context, private val audible: Audible, private val playback: Playback, private val scope: CoroutineScope) {
    val choices = ReadingChoices(context)

    // Opens files as the player does, so the times agree.
    private val sources = audible.dataSources(DefaultDataSource.Factory(context))
    private val engine = ReadAlongEngine(context, scope, playback.now.map { it?.loading == true }) { MediaExtractorCompat(audioExtractors(), sources) }
    val models = engine.models

    private val tries = MutableStateFlow(0)

    private data class Wanted(val book: Book, val isHere: Boolean, val download: Download?, val language: SpokenLanguage, val tries: Int)

    /** Null while nothing is in the player. */
    val state: StateFlow<ReadAlongState?> = combine(
        playback.now.map { it?.book }.distinctUntilChanged(), audible.downloads.all, choices.languages, tries,
    ) { book, downloads, languages, tries ->
        if (book == null) return@combine null
        val download = if (book.id.startsWith(AUDIBLE)) downloads[book.id.removePrefix(AUDIBLE)] else null
        val isHere = !book.id.startsWith(AUDIBLE) || download is Download.Done
        Wanted(book, isHere, download, languages[book.id] ?: SpokenLanguage.English, tries)
    }.distinctUntilChanged().flatMapLatest { wanted ->
        when {
            wanted == null -> flowOf(null)
            wanted.isHere -> read(wanted.book, wanted.language)
            else -> flowOf(ReadAlongState.NeedsBook(wanted.download))
        }
    }.stateIn(scope, SharingStarted.Eagerly, null)

    fun downloadBook() {
        val id = playback.now.value?.book?.id ?: return
        audible.library.books.value?.find { it.id == id }?.let(audible.downloads::start)
    }

    fun tryAgain() = tries.update { it + 1 }

    /** Deletes what was written of a book. */
    fun forget(bookId: String) {
        choices.forget(bookId)
        scope.launch { engine.forget(bookId) }
    }

    private fun read(book: Book, language: SpokenLanguage): Flow<ReadAlongState> =
        models.state(language.model).flatMapLatest { model ->
            if (model != ModelState.Ready) return@flatMapLatest flowOf(ReadAlongState.NeedsSpeech(language, model))
            val narration = Narration(book.id, language, book.parts.map { Narration.Part(it.uri.toUri(), it.lengthMs) })
            engine.follow(narration) { withContext(Dispatchers.Main.immediate) { playback.positionMs } }
                .map<_, ReadAlongState> { ReadAlongState.Reading(it.text, it.rest) }
                .catch { error -> if (error is IOException) emit(ReadAlongState.Failed) else throw error }
        }
}
