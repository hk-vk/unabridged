package io.github.hkvk.unabridged.readalong

import android.content.Context
import androidx.annotation.FontRes
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontVariation
import androidx.compose.ui.text.font.FontWeight
import androidx.core.content.edit
import io.github.hkvk.unabridged.R
import io.github.hkvk.unabridged.readalong.engine.SpokenLanguage
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow

/** The desktop app's reading fonts. */
enum class ReadingFont(val label: String, val note: String, @FontRes file: Int, weight: Int = 400) {
    Literata("Literata", "Literary serif", R.font.literata, 450),
    SourceSerif("Source Serif 4", "Book serif for non-fiction", R.font.source_serif),
    Newsreader("Newsreader", "Compact editorial serif", R.font.newsreader),
    SourceSans("Source Sans 3", "Warm reading sans", R.font.source_sans),
    Atkinson("Atkinson Hyperlegible", "High clarity for low vision", R.font.atkinson_hyperlegible),
    Lexend("Lexend", "Made for reading fluency", R.font.lexend);

    val weight = FontWeight(weight)
    val family = FontFamily(Font(file, this.weight, variationSettings = FontVariation.Settings(FontVariation.weight(weight))))
}

val READING_SIZES = listOf(21f, 23f, 25f, 28f, 32f, 37f, 43f)

/** How the text looks. [size] counts into [READING_SIZES]. */
data class ReadingLook(val font: ReadingFont = ReadingFont.Literata, val size: Int = 2)

/** What the listener chose for read along. */
class ReadingChoices(context: Context) {
    private val saved = context.getSharedPreferences("reading", Context.MODE_PRIVATE)

    private val _look = MutableStateFlow(
        ReadingLook(
            ReadingFont.entries.find { it.name == saved.getString("font", null) } ?: ReadingFont.Literata,
            saved.getInt("size", 2).coerceIn(READING_SIZES.indices),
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
        saved.edit { putString("font", look.font.name).putInt("size", look.size) }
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
