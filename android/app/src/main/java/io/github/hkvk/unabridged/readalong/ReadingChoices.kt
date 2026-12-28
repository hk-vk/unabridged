package io.github.hkvk.unabridged.readalong

import android.content.Context
import android.content.SharedPreferences
import androidx.annotation.FontRes
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.core.content.edit
import io.github.hkvk.unabridged.R
import io.github.hkvk.unabridged.readalong.engine.SpokenLanguage
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow

/** The desktop app's reading fonts. */
enum class ReadingFont(val label: String, val note: String, @FontRes regular: Int, @FontRes bold: Int) {
    Literata("Literata", "Literary serif", R.font.literata, R.font.literata_bold),
    SourceSerif("Source Serif 4", "Book serif for non-fiction", R.font.source_serif, R.font.source_serif_bold),
    Newsreader("Newsreader", "Compact editorial serif", R.font.newsreader, R.font.newsreader_bold),
    SourceSans("Source Sans 3", "Warm reading sans", R.font.source_sans, R.font.source_sans_bold),
    Atkinson("Atkinson Hyperlegible", "High clarity for low vision", R.font.atkinson_hyperlegible, R.font.atkinson_hyperlegible_bold),
    Lexend("Lexend", "Made for reading fluency", R.font.lexend, R.font.lexend_bold);

    val family = FontFamily(Font(regular), Font(bold, FontWeight.Bold))
}

/** As the desktop app's, against the usual size. */
val READING_SIZES = listOf(0.85f, 1f, 1.15f, 1.3f, 1.5f, 1.75f, 2f, 2.3f)

enum class LineStyle(val label: String) { WordByWord("Word by word"), Sentences("Sentences") }

/** Where the spoken line rests, as a [share] of the text's height. */
enum class LinePlace(val share: Float) { Top(0.12f), Middle(0.32f), Bottom(0.6f) }

/** How the lines that are yet to be spoken look. */
enum class LinesAhead { Show, Faded, Blurred, Dots, Blocks, Hidden }

/** How the text looks. [size] counts into [READING_SIZES]. */
data class ReadingLook(
    val font: ReadingFont = ReadingFont.Literata,
    val size: Int = 1,
    val style: LineStyle = LineStyle.WordByWord,
    val place: LinePlace = LinePlace.Middle,
    val ahead: LinesAhead = LinesAhead.Show,
)

/** What the listener chose for read along. */
class ReadingChoices(context: Context) {
    private val saved = context.getSharedPreferences("reading", Context.MODE_PRIVATE)

    private val _look = MutableStateFlow(
        ReadingLook(
            saved.choice("font", ReadingFont.Literata),
            saved.getInt("scale", 1).coerceIn(READING_SIZES.indices),
            saved.choice("style", LineStyle.WordByWord),
            saved.choice("place", LinePlace.Middle),
            saved.choice("ahead", LinesAhead.Show),
        ),
    )
    val look: StateFlow<ReadingLook> = _look.asStateFlow()

    private val _languages = MutableStateFlow(
        saved.all.filterKeys { it.startsWith(LANGUAGE) }.mapNotNull { (key, name) ->
            SpokenLanguage.entries.find { it.name == name }?.let { key.removePrefix(LANGUAGE) to it }
        }.toMap(),
    )

    /** By book ID. A book that isn't here is taken to be in English, as on desktop. */
    val languages: StateFlow<Map<String, SpokenLanguage>> = _languages.asStateFlow()

    fun setLook(look: ReadingLook) {
        _look.value = look
        saved.edit {
            putString("font", look.font.name)
            putInt("scale", look.size)
            putString("style", look.style.name)
            putString("place", look.place.name)
            putString("ahead", look.ahead.name)
        }
    }

    fun setLanguage(bookId: String, language: SpokenLanguage) {
        _languages.value += bookId to language
        saved.edit { putString(LANGUAGE + bookId, language.name) }
    }

    fun forget(bookId: String) {
        _languages.value -= bookId
        saved.edit { remove(LANGUAGE + bookId) }
    }

    private companion object {
        const val LANGUAGE = "language:"
    }
}

private inline fun <reified T : Enum<T>> SharedPreferences.choice(key: String, usual: T): T =
    enumValues<T>().find { it.name == getString(key, null) } ?: usual
