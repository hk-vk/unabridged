package io.github.hkvk.unabridged.ui.readalong

import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts.OpenDocument
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.github.hkvk.unabridged.readalong.AddedFont
import io.github.hkvk.unabridged.readalong.BookFont
import io.github.hkvk.unabridged.readalong.LinePlace
import io.github.hkvk.unabridged.readalong.LineStyle
import io.github.hkvk.unabridged.readalong.LinesAhead
import io.github.hkvk.unabridged.readalong.PhoneFont
import io.github.hkvk.unabridged.readalong.READING_SIZES
import io.github.hkvk.unabridged.readalong.ReadingChoices
import io.github.hkvk.unabridged.readalong.ReadingLook
import io.github.hkvk.unabridged.readalong.engine.SpokenLanguage
import io.github.hkvk.unabridged.theme.Type
import io.github.hkvk.unabridged.ui.kit.LetterButton
import io.github.hkvk.unabridged.ui.kit.Text
import io.github.hkvk.unabridged.ui.kit.pressable
import io.github.hkvk.unabridged.ui.sheet.SheetColors
import io.github.hkvk.unabridged.ui.sheet.SheetHost
import io.github.hkvk.unabridged.ui.sheet.SheetState
import io.github.hkvk.unabridged.ui.sheet.Tiles
import io.github.hkvk.unabridged.ui.sheet.forButtons
import io.github.hkvk.unabridged.ui.sheet.removeFont
import io.github.hkvk.unabridged.ui.sheet.retranscribeBook
import kotlinx.coroutines.launch

/** Whole sentences are longer, so they are smaller. */
private const val LINE_SP = 27f
private const val SENTENCE_SP = 22f

/** Many file apps don't know fonts, and call them plain bytes. */
private val fontTypes = arrayOf("font/*", "application/x-font-ttf", "application/x-font-otf", "application/vnd.ms-opentype", "application/octet-stream")

/** The book's words in the listener's font and size. */
fun ReadingLook.textStyle(): TextStyle = Type.readLine.copy(
    fontFamily = font.family,
    fontWeight = font.weight,
    fontSize = (READING_SIZES[size] * if (style == LineStyle.Sentences) SENTENCE_SP else LINE_SP).sp,
)

/** Without a [book] in the player there is no spoken language to ask about. */
@Composable
fun ReadingSheet(state: SheetState, choices: ReadingChoices, book: ReadingBook?, colors: SheetColors) {
    val look by choices.look.collectAsStateWithLifecycle()
    val languages by choices.languages.collectAsStateWithLifecycle()
    val added by choices.added.collectAsStateWithLifecycle()
    val scope = rememberCoroutineScope()
    var notAFont by remember { mutableStateOf(false) }
    val pickFont = rememberLauncherForActivityResult(OpenDocument()) { file ->
        if (file != null) scope.launch { notAFont = !choices.addFont(file) }
    }
    SheetHost(state, "Text", colors) {
        LazyColumn(verticalArrangement = Arrangement.spacedBy(4.dp)) {
            item {
                Row(Modifier.padding(bottom = 8.dp), Arrangement.spacedBy(8.dp)) {
                    LetterButton("Smaller text", 17f, look.size > 0, Modifier.weight(1f), colors.forButtons()) {
                        choices.setLook(look.copy(size = look.size - 1))
                    }
                    LetterButton("Larger text", 27f, look.size < READING_SIZES.lastIndex, Modifier.weight(1f), colors.forButtons()) {
                        choices.setLook(look.copy(size = look.size + 1))
                    }
                }
            }
            item {
                Column(Modifier.padding(bottom = 10.dp), Arrangement.spacedBy(8.dp)) {
                    Tiles(LineStyle.entries.map { it.label }, look.style.ordinal, colors) { choices.setLook(look.copy(style = LineStyle.entries[it])) }
                    Label("Current line", colors)
                    Tiles(LinePlace.entries.map { it.name }, look.place.ordinal, colors) { choices.setLook(look.copy(place = LinePlace.entries[it])) }
                    Label("Lines ahead", colors)
                    Tiles(LinesAhead.entries.map { it.name }, look.ahead.ordinal, colors) { choices.setLook(look.copy(ahead = LinesAhead.entries[it])) }
                    Label("Font", colors)
                }
            }
            items(BookFont.entries + PhoneFont + added, { it.key }) { font ->
                val style = Type.section.copy(fontFamily = font.family, fontWeight = font.weight)
                OneOf(font.label, font.note, font == look.font, colors, style, onLongClick = (font as? AddedFont)?.let { { state.ask(removeFont(it.label) { choices.removeFont(it) }) } }) {
                    choices.setLook(look.copy(font = font))
                }
            }
            item {
                val note = if (notAFont) "That file isn’t a font this phone can use" else "Pick a TTF or OTF file on this phone"
                OneOf("Add a font", note, false, colors, role = Role.Button) { pickFont.launch(fontTypes) }
            }
            if (book != null) item {
                OneOf("Spoken language", (languages[book.id] ?: SpokenLanguage.English).name, false, colors, role = Role.Button, onClick = book.onLanguage)
            }
            if (book != null && book.onRetranscribeChapter != null) item {
                Column(Modifier.padding(top = 6.dp, bottom = 4.dp), Arrangement.spacedBy(8.dp)) {
                    Label("Transcribe", colors)
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        TranscribeTile(
                            label = "This chapter",
                            note = "Re-transcribe now",
                            colors = colors,
                            modifier = Modifier.weight(1f),
                        ) {
                            state.hide()
                            book.onRetranscribeChapter.invoke()
                        }
                        if (!book.isStreamed && book.onTranscribeWholeBook != null) {
                            val wholeLabel = when {
                                book.allTranscribed -> "Re-transcribe book"
                                book.wholeBookActive -> "Stop whole book"
                                else -> "Whole book"
                            }
                            val wholeNote = when {
                                book.allTranscribed -> "Clears saved text"
                                book.wholeBookActive -> "Running in background"
                                else -> "From playhead"
                            }
                            TranscribeTile(
                                label = wholeLabel,
                                note = wholeNote,
                                colors = colors,
                                modifier = Modifier.weight(1f),
                            ) {
                                when {
                                    book.allTranscribed -> state.ask(retranscribeBook(book.title) { book.onTranscribeWholeBook.invoke() })
                                    book.wholeBookActive && book.onStopWholeBook != null -> {
                                        state.hide()
                                        book.onStopWholeBook.invoke()
                                    }
                                    else -> {
                                        state.hide()
                                        book.onTranscribeWholeBook.invoke()
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

/** What the listener can do with the text of the book in the player. */
class ReadingBook(
    val id: String,
    val title: String = "",
    val allTranscribed: Boolean = false,
    val isStreamed: Boolean = false,
    val wholeBookActive: Boolean = false,
    val onRetranscribeChapter: (() -> Unit)? = null,
    val onTranscribeWholeBook: (() -> Unit)? = null,
    val onStopWholeBook: (() -> Unit)? = null,
    val onLanguage: () -> Unit,
)

@Composable
private fun TranscribeTile(
    label: String,
    note: String,
    colors: SheetColors,
    modifier: Modifier = Modifier,
    onClick: () -> Unit,
) = Column(
    modifier
        .background(colors.chosen, RoundedCornerShape(16.dp))
        .pressable(role = Role.Button, pressedScale = 0.98f, onClick = onClick)
        .padding(horizontal = 12.dp, vertical = 10.dp),
    Arrangement.spacedBy(2.dp),
) {
    Text(label, Type.button, color = colors.onChosen)
    Text(note, Type.small, color = colors.onChosen.copy(alpha = 0.78f))
}

@Composable
private fun Label(text: String, colors: SheetColors) =
    Text(text, Type.small, Modifier.padding(start = 14.dp, top = 8.dp).semantics { heading() }, colors.text.copy(alpha = 0.76f))

/** For a book that doesn't say what language it is in, or says it wrong. */
@Composable
fun LanguageSheet(state: SheetState, choices: ReadingChoices, bookId: String, colors: SheetColors) {
    val languages by choices.languages.collectAsStateWithLifecycle()
    val chosen = languages[bookId] ?: SpokenLanguage.English
    SheetHost(state, "Spoken language", colors) {
        LazyColumn(verticalArrangement = Arrangement.spacedBy(4.dp)) {
            items(SpokenLanguage.entries) { language ->
                OneOf(language.name, null, language == chosen, colors) {
                    choices.setLanguage(bookId, language)
                    state.hide()
                }
            }
        }
    }
}

@Composable
private fun OneOf(
    label: String,
    note: String?,
    isChosen: Boolean,
    colors: SheetColors,
    style: TextStyle = Type.button,
    role: Role = Role.RadioButton,
    onLongClick: (() -> Unit)? = null,
    onClick: () -> Unit,
) = Column(
    Modifier.fillMaxWidth().pressable(role = role, pressedScale = 0.98f, onLongClick = onLongClick, onClick = onClick)
        .semantics { if (role == Role.RadioButton) selected = isChosen }
        .then(if (isChosen) Modifier.background(colors.chosen, RoundedCornerShape(20.dp)) else Modifier)
        .heightIn(min = 52.dp)
        .padding(horizontal = 14.dp, vertical = 9.dp),
    Arrangement.Center,
) {
    val color = if (isChosen) colors.onChosen else colors.text
    Text(label, style, color = color)
    if (note != null) Text(note, Type.small, color = color.copy(alpha = 0.76f))
}
