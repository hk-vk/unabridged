package io.github.hkvk.unabridged.ui.readalong

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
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
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.github.hkvk.unabridged.readalong.LinePlace
import io.github.hkvk.unabridged.readalong.LineStyle
import io.github.hkvk.unabridged.readalong.LinesAhead
import io.github.hkvk.unabridged.readalong.READING_SIZES
import io.github.hkvk.unabridged.readalong.ReadingChoices
import io.github.hkvk.unabridged.readalong.ReadingFont
import io.github.hkvk.unabridged.readalong.ReadingLook
import io.github.hkvk.unabridged.readalong.engine.SpokenLanguage
import io.github.hkvk.unabridged.theme.Type
import io.github.hkvk.unabridged.ui.kit.Text
import io.github.hkvk.unabridged.ui.kit.pressable
import io.github.hkvk.unabridged.ui.sheet.SheetColors
import io.github.hkvk.unabridged.ui.sheet.SheetHost
import io.github.hkvk.unabridged.ui.sheet.SheetState
import io.github.hkvk.unabridged.ui.sheet.Tiles

/** Whole sentences are longer, so they are smaller. */
private const val LINE_SP = 27f
private const val SENTENCE_SP = 22f

/** The book's words in the listener's font and size. */
fun ReadingLook.textStyle(): TextStyle = Type.readLine.copy(
    fontFamily = font.family,
    fontWeight = FontWeight.Bold,
    fontSize = (READING_SIZES[size] * if (style == LineStyle.Sentences) SENTENCE_SP else LINE_SP).sp,
)

/** Without a [book] in the player there is nothing to search and no spoken language to ask about. */
@Composable
fun ReadingSheet(state: SheetState, choices: ReadingChoices, book: ReadingBook?, colors: SheetColors) {
    val look by choices.look.collectAsStateWithLifecycle()
    val languages by choices.languages.collectAsStateWithLifecycle()
    SheetHost(state, "Text", colors) {
        LazyColumn(verticalArrangement = Arrangement.spacedBy(4.dp)) {
            item {
                Row(Modifier.padding(bottom = 8.dp), Arrangement.spacedBy(8.dp)) {
                    SizeButton("Smaller text", 17f, look.size > 0, colors, Modifier.weight(1f)) {
                        choices.setLook(look.copy(size = look.size - 1))
                    }
                    SizeButton("Larger text", 27f, look.size < READING_SIZES.lastIndex, colors, Modifier.weight(1f)) {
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
            items(ReadingFont.entries) { font ->
                val style = Type.section.copy(fontFamily = font.family, fontWeight = FontWeight.Normal)
                OneOf(font.label, font.note, font == look.font, colors, style) { choices.setLook(look.copy(font = font)) }
            }
            if (book != null) item {
                OneOf("Search the text", null, false, colors, role = Role.Button, onClick = book.onSearch)
                OneOf("Spoken language", (languages[book.id] ?: SpokenLanguage.English).name, false, colors, role = Role.Button, onClick = book.onLanguage)
            }
        }
    }
}

/** What the listener can do with the text of the book in the player. */
class ReadingBook(val id: String, val onSearch: () -> Unit, val onLanguage: () -> Unit)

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
private fun SizeButton(label: String, size: Float, enabled: Boolean, colors: SheetColors, modifier: Modifier, onClick: () -> Unit) = Box(
    (if (enabled) modifier.pressable(label, onClick = onClick) else modifier.semantics { contentDescription = label })
        .graphicsLayer { alpha = if (enabled) 1f else 0.4f }
        .background(colors.fill, RoundedCornerShape(20.dp))
        .heightIn(min = 60.dp),
    Alignment.Center,
) { Text("A", Type.section.copy(fontSize = size.sp), color = colors.text) }

@Composable
private fun OneOf(
    label: String,
    note: String?,
    isChosen: Boolean,
    colors: SheetColors,
    style: TextStyle = Type.button,
    role: Role = Role.RadioButton,
    onClick: () -> Unit,
) = Column(
    Modifier.fillMaxWidth().pressable(role = role, pressedScale = 0.98f, onClick = onClick)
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
