package io.github.hkvk.unabridged.ui.readalong

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.input.TextFieldLineLimits
import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.foundation.text.input.rememberTextFieldState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import io.github.hkvk.unabridged.R
import io.github.hkvk.unabridged.book.Chapter
import io.github.hkvk.unabridged.book.clockTime
import io.github.hkvk.unabridged.readalong.Found
import io.github.hkvk.unabridged.readalong.engine.TimedText
import io.github.hkvk.unabridged.readalong.find
import io.github.hkvk.unabridged.theme.BookColors
import io.github.hkvk.unabridged.theme.Type
import io.github.hkvk.unabridged.ui.kit.Icon
import io.github.hkvk.unabridged.ui.kit.IconButton
import io.github.hkvk.unabridged.ui.kit.Text
import io.github.hkvk.unabridged.ui.kit.pressable
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

private class Hits(val chapters: List<Chapter>, val sentences: List<Found>)

/** Finds words in the text written so far and in the chapters' names. */
@Composable
fun TextSearch(
    text: TimedText,
    chapters: List<Chapter>,
    colors: BookColors,
    side: Dp,
    onJump: (Long) -> Unit,
    query: TextFieldState = rememberTextFieldState(),
    onClose: () -> Unit,
) = Column(Modifier.fillMaxSize().padding(top = 14.dp)) {
    val wanted = query.text.toString()
    val hits by produceState<Hits?>(null, text, wanted) {
        value = if (wanted.isBlank()) null else withContext(Dispatchers.Default) {
            Hits(chapters.filter { it.title.contains(wanted.trim(), ignoreCase = true) }, text.find(wanted))
        }
    }
    Field(query, colors, Modifier.padding(horizontal = 14.dp), onClose)
    val found = hits ?: return@Column
    fun jump(ms: Long) {
        onJump(ms)
        onClose()
    }
    // The keyboard may cover the lower part.
    LazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(side, 10.dp, side, 320.dp)) {
        if (found.chapters.isEmpty() && found.sentences.isEmpty()) {
            item { Text("Nothing found so far", Type.body, Modifier.padding(vertical = 14.dp), colors.onField) }
        }
        if (found.chapters.isNotEmpty()) {
            item { Heading("Chapters", colors) }
            items(found.chapters) { chapter ->
                Hit(marked(chapter.title, chapter.title.indexOf(wanted.trim(), ignoreCase = true).let { it until it + wanted.trim().length }, colors), chapter.startMs, colors, ::jump)
            }
        }
        if (found.sentences.isNotEmpty()) {
            item { Heading("In the text", colors) }
            items(found.sentences) { Hit(marked(it.text, it.at, colors), it.startMs, colors, ::jump) }
        }
    }
}

@Composable
private fun Field(query: TextFieldState, colors: BookColors, modifier: Modifier, onClose: () -> Unit) = Row(
    modifier.fillMaxWidth().background(Color.White.copy(alpha = 0.1f), CircleShape).heightIn(min = 50.dp).padding(start = 16.dp),
    Arrangement.spacedBy(10.dp),
    Alignment.CenterVertically,
) {
    val focus = remember { FocusRequester() }
    Icon(R.drawable.ic_search, colors.onField, 20.dp)
    BasicTextField(
        query,
        Modifier.weight(1f).focusRequester(focus).semantics { contentDescription = "Search the text and chapters" },
        textStyle = Type.button.copy(color = colors.onField),
        lineLimits = TextFieldLineLimits.SingleLine,
        cursorBrush = SolidColor(colors.light),
        decorator = { field ->
            if (query.text.isEmpty()) Text("Words or a chapter", Type.button, color = colors.onField.copy(alpha = 0.72f), maxLines = 1)
            field()
        },
    )
    IconButton(R.drawable.ic_cancel, "Close search", colors.onField, onClose, iconSize = 20.dp)
    LaunchedEffect(Unit) { focus.requestFocus() }
}

@Composable
private fun Heading(text: String, colors: BookColors) =
    Text(text, Type.small, Modifier.padding(top = 12.dp, bottom = 2.dp).semantics { heading() }, colors.onField.copy(alpha = 0.76f))

@Composable
private fun Hit(text: AnnotatedString, startMs: Long, colors: BookColors, onJump: (Long) -> Unit) = Row(
    Modifier.fillMaxWidth().pressable(pressedScale = 0.98f) { onJump(startMs) }.heightIn(min = 52.dp).padding(vertical = 9.dp),
    Arrangement.spacedBy(14.dp),
    Alignment.CenterVertically,
) {
    BasicText(text, Modifier.weight(1f), Type.body.copy(color = colors.onField.copy(alpha = 0.84f)), overflow = TextOverflow.Ellipsis, maxLines = 3)
    Text(clockTime(startMs), Type.caption.copy(fontFeatureSettings = "tnum"), color = colors.onField.copy(alpha = 0.76f))
}

private fun marked(text: String, at: IntRange, colors: BookColors): AnnotatedString = buildAnnotatedString {
    append(text)
    addStyle(SpanStyle(colors.glow, fontWeight = FontWeight.SemiBold), at.first, at.last + 1)
}
