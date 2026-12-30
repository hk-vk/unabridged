package io.github.hkvk.unabridged.ui.settings

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.input.clearText
import androidx.compose.foundation.text.input.rememberTextFieldState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import io.github.hkvk.unabridged.R
import io.github.hkvk.unabridged.feedback.Conversation
import io.github.hkvk.unabridged.feedback.Line
import io.github.hkvk.unabridged.feedback.Standing
import io.github.hkvk.unabridged.theme.LocalPageColors
import io.github.hkvk.unabridged.theme.Type
import io.github.hkvk.unabridged.ui.kit.Icon
import io.github.hkvk.unabridged.ui.kit.QuietButton
import io.github.hkvk.unabridged.ui.kit.SolidButton
import io.github.hkvk.unabridged.ui.kit.Text
import io.github.hkvk.unabridged.ui.kit.pressable
import java.time.Instant
import java.time.LocalDate
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.util.Locale
import kotlinx.coroutines.launch

/** What was sent from this phone, and where each message stands. */
@Composable
fun YourFeedbackPage(all: List<Conversation>, onBack: () -> Unit, onOpen: (Conversation) -> Unit, inside: PaddingValues) =
    Column(Modifier.widthIn(max = 560.dp).fillMaxSize().verticalScroll(rememberScrollState()).padding(inside)) {
        SettingsTitle("Your feedback", onBack)
        SettingsGroup(null, all.map { one -> { ConversationRow(one) { onOpen(one) } } }, lineStart = 16.dp)
        Text("Kept on this phone only.", Type.small, Modifier.padding(horizontal = 32.dp, vertical = 12.dp), LocalPageColors.current.soft)
    }

@Composable
private fun ConversationRow(one: Conversation, onClick: () -> Unit) = Row(
    Modifier.pressable(pressedScale = 0.98f, onClick = onClick).fillMaxWidth().heightIn(min = 56.dp)
        .padding(start = 16.dp, end = 14.dp, top = 9.dp, bottom = 9.dp),
    Arrangement.spacedBy(12.dp),
    Alignment.CenterVertically,
) {
    val colors = LocalPageColors.current
    val firstLine = one.lines.firstOrNull()?.text?.lineSequence()?.firstOrNull().orEmpty()
    val lastAt = one.lines.lastOrNull()?.atMs
    Column(Modifier.weight(1f)) {
        Text(firstLine, Type.button, maxLines = 1)
        Text(
            if (lastAt != null) "${one.standing.name}, ${day(lastAt)}" else one.standing.name,
            Type.caption,
            color = colors.soft,
        )
    }
    if (one.unread) NewDot(Modifier.semantics { contentDescription = "New reply" })
    Icon(R.drawable.ic_chevron_down, colors.soft, 16.dp, Modifier.rotate(-90f))
}

/** Marks something the listener hasn't opened yet. */
@Composable
fun NewDot(modifier: Modifier) = Box(modifier.size(9.dp).background(LocalPageColors.current.accent, CircleShape))

/** One conversation. [onReply] gives null once the reply was sent, or what went wrong, in words for the listener. */
@Composable
fun ConversationPage(one: Conversation, onBack: () -> Unit, onReply: suspend (String) -> String?, inside: PaddingValues) =
    Column(Modifier.widthIn(max = 560.dp).fillMaxSize().imePadding().verticalScroll(rememberScrollState()).padding(inside)) {
        SettingsTitle("Your feedback", onBack)
        Column(Modifier.padding(horizontal = 20.dp), Arrangement.spacedBy(14.dp)) {
            val state = when {
                one.gone -> "This conversation is no longer available."
                one.standing == Standing.Sent -> "Sent. No reply yet."
                else -> one.standing.name
            }
            Text(state, Type.body, Modifier.semantics { liveRegion = LiveRegionMode.Polite }, LocalPageColors.current.soft)
            one.lines.forEach { Message(it) }
            if (!one.gone) Reply(one.standing == Standing.Done, onReply)
        }
    }

/** The developer's messages sit on a ground of their own. */
@Composable
private fun Message(line: Line) {
    val colors = LocalPageColors.current
    val ground = if (line.fromDeveloper) Modifier.background(colors.fill, RoundedCornerShape(20.dp)).padding(horizontal = 16.dp, vertical = 14.dp) else Modifier
    Column(Modifier.fillMaxWidth().then(ground).semantics(mergeDescendants = true) {}, Arrangement.spacedBy(4.dp)) {
        Text("${if (line.fromDeveloper) "Developer" else "You"}, ${day(line.atMs)}", Type.caption, color = colors.soft)
        Text(line.text, Type.body)
    }
}

@Composable
private fun Reply(done: Boolean, onReply: suspend (String) -> String?) {
    val message = rememberTextFieldState()
    var writing by rememberSaveable { mutableStateOf(false) }
    var sending by remember { mutableStateOf(false) }
    var problem by remember { mutableStateOf<String?>(null) }
    val scope = rememberCoroutineScope()
    if (!writing) return QuietButton(if (done) "Still not right? Reply" else "Reply") { writing = true }
    val focus = remember { FocusRequester() }
    LaunchedEffect(Unit) { focus.requestFocus() }
    Field(message, "Your reply", "Write your reply", Modifier.heightIn(min = 120.dp).focusRequester(focus))
    problem?.let { Text(it, Type.body, Modifier.semantics { liveRegion = LiveRegionMode.Polite }, LocalPageColors.current.accent) }
    SolidButton(if (sending) "Sending…" else "Send reply") {
        if (sending) return@SolidButton
        sending = true
        scope.launch {
            problem = onReply(message.text.toString())
            sending = false
            if (problem == null) {
                message.clearText()
                writing = false
            }
        }
    }
}

private val thisYear = DateTimeFormatter.ofPattern("d MMM", Locale.ENGLISH)
private val anotherYear = DateTimeFormatter.ofPattern("d MMM yyyy", Locale.ENGLISH)

private fun day(atMs: Long): String {
    val date = Instant.ofEpochMilli(atMs).atZone(ZoneId.systemDefault()).toLocalDate()
    return date.format(if (date.year == LocalDate.now().year) thisYear else anotherYear)
}
