package io.github.hkvk.unabridged.readalong

import android.content.Context
import android.content.SharedPreferences
import android.graphics.Typeface
import android.net.Uri
import android.provider.OpenableColumns
import androidx.annotation.FontRes
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontVariation
import androidx.compose.ui.text.font.FontWeight
import androidx.core.content.edit
import io.github.hkvk.unabridged.R
import io.github.hkvk.unabridged.readalong.engine.SpeechModel
import io.github.hkvk.unabridged.readalong.engine.SpokenLanguage
import java.io.File
import java.io.IOException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.withContext

/** A font for the book's words. [key] is what the choice is saved as. */
sealed interface ReadingFont {
    val key: String
    val label: String
    val note: String
    val weight: FontWeight
    val family: FontFamily
}

/** Whatever the phone writes with, which some phones let people change. */
data object PhoneFont : ReadingFont {
    override val key = "Phone"
    override val label = "Your phone’s font"
    override val note = "The one Android uses everywhere"
    override val weight = FontWeight.Normal
    override val family = FontFamily.Default
}

/** A font file the listener added. */
data class AddedFont(val file: File) : ReadingFont {
    override val key get() = "file:${file.name}"
    override val label get() = fontLabel(file.name)
    override val note get() = "Added by you. Hold to remove"
    override val weight get() = FontWeight.Normal
    override val family by lazy { FontFamily(Font(file)) }
}

/** "Merriweather_Sans-Regular.ttf" as "Merriweather Sans". */
fun fontLabel(fileName: String): String {
    val stem = fileName.substringBeforeLast('.')
    return stem.replace(Regex("[-_ ](Regular|VF|VariableFont.*)$", RegexOption.IGNORE_CASE), "").replace(Regex("[-_ ]+"), " ").trim().ifEmpty { stem }
}

/** The desktop app's reading fonts. */
enum class BookFont(override val label: String, override val note: String, @FontRes file: Int, weight: Int = 400) : ReadingFont {
    Literata("Literata", "Literary serif", R.font.literata, 450),
    SourceSerif("Source Serif 4", "Book serif for non-fiction", R.font.source_serif),
    Newsreader("Newsreader", "Compact editorial serif", R.font.newsreader),
    SourceSans("Source Sans 3", "Warm reading sans", R.font.source_sans),
    Atkinson("Atkinson Hyperlegible", "High clarity for low vision", R.font.atkinson_hyperlegible),
    Lexend("Lexend", "Made for reading fluency", R.font.lexend);

    override val key get() = name
    override val weight = FontWeight(weight)
    override val family = FontFamily(Font(file, this.weight, variationSettings = FontVariation.Settings(FontVariation.weight(weight))))
}

/** As the desktop app's, against the usual size. */
val READING_SIZES = listOf(0.85f, 1f, 1.15f, 1.3f, 1.5f, 1.75f, 2f, 2.3f)

enum class LineStyle(val label: String) { WordByWord("Word by word"), Sentences("Sentences") }

/** Where the spoken line rests, as a [share] of the text's height. */
enum class LinePlace(val share: Float) { Top(0.12f), Middle(0.32f), Bottom(0.6f) }

/** How the lines that are yet to be spoken look. */
enum class LinesAhead { Show, Faded, Blurred, Dots, Blocks, Hidden }

/** How Read along learns character and place names for a book. */
enum class NameEnrichment(val label: String) {
    Off("Off"),
    Device("On phone"),
    Online("Online"),
}

/** How the text looks. [size] counts into [READING_SIZES]. */
data class ReadingLook(
    val font: ReadingFont = BookFont.Literata,
    val size: Int = 1,
    val style: LineStyle = LineStyle.WordByWord,
    val place: LinePlace = LinePlace.Middle,
    val ahead: LinesAhead = LinesAhead.Show,
)

/** What the listener chose for read along. */
class ReadingChoices(context: Context) {
    private val saved = context.getSharedPreferences("reading", Context.MODE_PRIVATE)

    private val files = context.contentResolver
    private val folder = File(context.filesDir, "fonts")

    private val _added = MutableStateFlow(folder.listFiles().orEmpty().filterNot { it.name.endsWith(PART) }.sortedBy { it.name.lowercase() }.map(::AddedFont))

    /** The fonts the listener added. */
    val added: StateFlow<List<AddedFont>> = _added.asStateFlow()

    private val _look = MutableStateFlow(
        ReadingLook(
            savedFont(),
            saved.getInt("scale", 1).coerceIn(READING_SIZES.indices),
            saved.choice("style", LineStyle.WordByWord),
            saved.choice("place", LinePlace.Middle),
            saved.choice("ahead", LinesAhead.Show),
        ),
    )
    val look: StateFlow<ReadingLook> = _look.asStateFlow()

    private val _nameEnrichment = MutableStateFlow(saved.choice("nameEnrichment", NameEnrichment.Online))

    /** How Read along learns character and place names for a book. */
    val nameEnrichment: StateFlow<NameEnrichment> = _nameEnrichment.asStateFlow()

    fun setNameEnrichment(mode: NameEnrichment) {
        _nameEnrichment.value = mode
        saved.edit { putString("nameEnrichment", mode.name) }
    }

    private val _languages = MutableStateFlow(
        saved.all.filterKeys { it.startsWith(LANGUAGE) }.mapNotNull { (key, name) ->
            SpokenLanguage.entries.find { it.name == name }?.let { key.removePrefix(LANGUAGE) to it }
        }.toMap(),
    )

    /** By book ID. A book that isn't here is taken to be in English, as on desktop. */
    val languages: StateFlow<Map<String, SpokenLanguage>> = _languages.asStateFlow()

    private val _addedLanguages = MutableStateFlow(
        saved.getStringSet(ADDED_LANGUAGES, null).orEmpty().mapNotNull { name -> SpokenLanguage.entries.find { it.name == name } }.toSet(),
    )

    /** Those the listener added in Settings, without a book in them. */
    val addedLanguages: StateFlow<Set<SpokenLanguage>> = _addedLanguages.asStateFlow()

    /** Takes the place of any other language that the same pack reads. */
    fun addLanguage(language: SpokenLanguage) = keepLanguages(addedAfter(language, _addedLanguages.value))

    /** For when [model] is deleted. */
    fun forgetLanguages(model: SpeechModel) = keepLanguages(_addedLanguages.value - model.languages)

    private fun keepLanguages(languages: Set<SpokenLanguage>) {
        _addedLanguages.value = languages
        saved.edit { putStringSet(ADDED_LANGUAGES, languages.map { it.name }.toSet()) }
    }

    fun setLook(look: ReadingLook) {
        _look.value = look
        saved.edit {
            putString("font", look.font.key)
            putInt("scale", look.size)
            putString("style", look.style.name)
            putString("place", look.place.name)
            putString("ahead", look.ahead.name)
        }
    }

    private fun savedFont(): ReadingFont {
        val key = saved.getString("font", null)
        return (BookFont.entries + PhoneFont + _added.value).find { it.key == key } ?: BookFont.Literata
    }

    /** Copies a font file into the app and reads with it. False when it isn't a font. */
    suspend fun addFont(picked: Uri): Boolean {
        val font = withContext(Dispatchers.IO) { copy(picked) } ?: return false
        _added.value = (_added.value.filterNot { it.file == font.file } + font).sortedBy { it.file.name.lowercase() }
        setLook(_look.value.copy(font = font))
        return true
    }

    /** Null when it can't be read, or isn't a font. */
    private fun copy(picked: Uri): AddedFont? {
        val name = files.query(picked, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { if (it.moveToFirst()) it.getString(0) else null }
        folder.mkdirs()
        val file = File(folder, File(name ?: "Font").name)
        val part = File(file.path + PART)
        try {
            files.openInputStream(picked)?.use { from -> part.outputStream().use(from::copyTo) } ?: return null
            // Something else in its place would close the app when the words are drawn.
            if (Typeface.Builder(part).build() == null || !part.renameTo(file)) return null
            return AddedFont(file)
        } catch (_: IOException) {
            return null
        } catch (_: RuntimeException) {
            return null
        } finally {
            part.delete()
        }
    }

    fun removeFont(font: AddedFont) {
        if (_look.value.font == font) setLook(_look.value.copy(font = BookFont.Literata))
        _added.value -= font
        font.file.delete()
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
        const val ADDED_LANGUAGES = "added languages"

        /** Ends the name of a font still being copied. */
        const val PART = ".part"
    }
}

private inline fun <reified T : Enum<T>> SharedPreferences.choice(key: String, usual: T): T =
    enumValues<T>().find { it.name == getString(key, null) } ?: usual

/** [before] with [language], and without the others its pack reads, as a pack goes by one name. */
internal fun addedAfter(language: SpokenLanguage, before: Set<SpokenLanguage>): Set<SpokenLanguage> {
    val pack = language.models.find { it.isPack } ?: return before + language
    return before - pack.languages + language
}
