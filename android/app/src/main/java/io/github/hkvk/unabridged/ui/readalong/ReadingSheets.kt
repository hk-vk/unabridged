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
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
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

/** The book's words in the listener's font and size. */
fun ReadingLook.textStyle(): TextStyle =
    Type.readLine.copy(fontFamily = font.family, fontWeight = font.weight, fontSize = READING_SIZES[size].sp)

/** Without a [bookId] there is no spoken language to ask about. */
@Composable
fun ReadingSheet(state: SheetState, choices: ReadingChoices, bookId: String?, colors: SheetColors, onLanguage: () -> Unit) {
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
            items(ReadingFont.entries) { font ->
                val style = Type.section.copy(fontFamily = font.family, fontWeight = font.weight)
                OneOf(font.label, font.note, font == look.font, colors, style) { choices.setLook(look.copy(font = font)) }
            }
            if (bookId != null) item {
                OneOf("Spoken language", (languages[bookId] ?: SpokenLanguage.English).name, false, colors, role = Role.Button, onClick = onLanguage)
            }
        }
    }
}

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
