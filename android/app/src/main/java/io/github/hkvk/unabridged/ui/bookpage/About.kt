package io.github.hkvk.unabridged.ui.bookpage

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.text.BasicText
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import io.github.hkvk.unabridged.account.inWords
import io.github.hkvk.unabridged.book.Chapter
import io.github.hkvk.unabridged.book.spokenTime
import io.github.hkvk.unabridged.theme.LocalPageColors
import io.github.hkvk.unabridged.theme.Type
import io.github.hkvk.unabridged.ui.kit.Text
import io.github.hkvk.unabridged.ui.kit.pressable
import io.github.hkvk.unabridged.ui.loading.Skeleton
import io.github.hkvk.unabridged.ui.loading.TextBlock

private const val SHORT_SUMMARY = 5

@Composable
fun Heading(text: String) = Text(text, Type.section, Modifier.padding(bottom = 10.dp).semantics { heading() })

/** What the book is about, or why that isn't here. */
@Composable
fun Summary(paragraphs: List<String>, missing: Missing?, onTryAgain: () -> Unit) {
    if (paragraphs.isNotEmpty()) return SummaryText(paragraphs.joinToString("\n\n"))
    when (missing) {
        Missing.OnItsWay -> Skeleton(Modifier.fillMaxWidth()) {
            Column { repeat(SHORT_SUMMARY) { TextBlock(Type.body, if (it == SHORT_SUMMARY - 1) 0.6f else 1f) } }
        }
        is Missing.NotFetched -> {
            val why = missing.problem?.inWords() ?: "The summary shows once you have a connection."
            Text(why, Type.body, Modifier.semantics { liveRegion = LiveRegionMode.Polite }, LocalPageColors.current.soft)
            if (missing.problem != null) MoreButton("Try again", onTryAgain)
        }
        null -> Unit
    }
}

@Composable
private fun SummaryText(text: String) {
    var whole by rememberSaveable(text) { mutableStateOf(false) }
    var isLong by remember(text) { mutableStateOf(false) }
    BasicText(
        text,
        style = Type.body.copy(color = LocalPageColors.current.ink),
        onTextLayout = { if (!whole) isLong = it.hasVisualOverflow },
        overflow = TextOverflow.Ellipsis,
        maxLines = if (whole) Int.MAX_VALUE else SHORT_SUMMARY,
    )
    if (isLong) MoreButton(if (whole) "Show less" else "Read more") { whole = !whole }
}

@Composable
fun MoreButton(label: String, onClick: () -> Unit) = Box(Modifier.pressable(onClick = onClick).heightIn(min = 48.dp), Alignment.CenterStart) {
    Text(label, Type.button, color = LocalPageColors.current.accent)
}

@Composable
fun ChapterRow(chapter: Chapter, isCurrent: Boolean, last: Boolean, onClick: () -> Unit) {
    val colors = LocalPageColors.current
    val style = Type.body.copy(fontWeight = if (isCurrent) FontWeight.SemiBold else FontWeight.Normal, fontFeatureSettings = "tnum")
    Row(
        Modifier.fillMaxWidth().pressable(pressedScale = 0.98f, onClick = onClick).semantics { selected = isCurrent }
            .lineBelow(!last).heightIn(min = 48.dp).padding(vertical = 13.dp),
        Arrangement.spacedBy(16.dp),
        Alignment.CenterVertically,
    ) {
        Text(chapter.title, style, Modifier.weight(1f), if (isCurrent) colors.accent else colors.ink, maxLines = 2)
        Text(spokenTime(chapter.lengthMs), style, color = if (isCurrent) colors.accent else colors.soft)
    }
}

@Composable
fun FactRow(name: String, value: String, last: Boolean, onClick: (() -> Unit)? = null) = Row(
    (if (onClick == null) Modifier else Modifier.pressable(pressedScale = 0.98f, onClick = onClick)).fillMaxWidth().semantics(mergeDescendants = true) {}.lineBelow(!last).padding(vertical = 13.dp),
    Arrangement.spacedBy(16.dp),
) {
    Text(name, Type.body, color = LocalPageColors.current.soft)
    val colors = LocalPageColors.current
    Text(value, Type.body.copy(textAlign = TextAlign.End), Modifier.weight(1f), if (onClick == null) colors.ink else colors.accent)
}

@Composable
private fun Modifier.lineBelow(on: Boolean): Modifier {
    if (!on) return this
    val color = LocalPageColors.current.hairline
    return drawBehind { drawLine(color, Offset(0f, size.height), Offset(size.width, size.height), 1.dp.toPx()) }
}
