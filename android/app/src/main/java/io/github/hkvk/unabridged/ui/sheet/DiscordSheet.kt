package io.github.hkvk.unabridged.ui.sheet

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import io.github.hkvk.unabridged.R
import io.github.hkvk.unabridged.audible.bridge.BadgeStyle
import io.github.hkvk.unabridged.audible.bridge.ButtonStyle
import io.github.hkvk.unabridged.audible.bridge.DiscordChoices
import io.github.hkvk.unabridged.audible.bridge.Listening
import io.github.hkvk.unabridged.audible.bridge.ProgressMode
import io.github.hkvk.unabridged.audible.bridge.ThirdLine
import io.github.hkvk.unabridged.audible.bridge.discordCard
import io.github.hkvk.unabridged.theme.Type
import io.github.hkvk.unabridged.ui.kit.BookCover
import io.github.hkvk.unabridged.ui.kit.Icon
import io.github.hkvk.unabridged.ui.kit.Text

/** Discord's own colours, as the card is seen there. */
private val ground = Color(0xFF111214)
private val card = Color(0xFF232428)
private val button = Color(0xFF383A40)
private val words = Color(0xFFF2F3F5)
private val quiet = Color(0xFFB5BAC1)

private val badges = listOf(BadgeStyle.DARK to "Dark", BadgeStyle.LIGHT to "Light", BadgeStyle.BOOK to "Book", BadgeStyle.NONE to "None")
private val progress = listOf(ProgressMode.CHAPTER to "Chapter", ProgressMode.BOOK to "Whole book", ProgressMode.OFF to "Off")
private val thirdLines = listOf(ThirdLine.CHAPTER to "Chapter", ThirdLine.ON_UNABRIDGED to "On Unabridged", ThirdLine.TIME_LEFT to "Time left")
private val buttons = listOf(ButtonStyle.APP_ONLY to "Get Unabridged", ButtonStyle.BOTH to "Audible + App", ButtonStyle.NONE to "Off")

/** What the card shows when nothing is being played, as on desktop. */
val sampleListening = Listening(
    "", "Long Winter Light", "Mara Ellison", "Ch. 8: Snowline", null, "https://www.audible.com/pd/B0PREVIEW",
    chapterElapsed = 750.0, chapterDuration = 1_800.0, bookElapsed = 12_600.0, bookDuration = 36_000.0, playing = true, rate = 1f,
)

/** What Discord shows of the book, with the desktop app's choices. Without a [listening] the card is a sample. */
@Composable
fun DiscordSheet(
    state: SheetState,
    listening: Listening?,
    choices: DiscordChoices,
    user: String?,
    colors: SheetColors,
    onChoose: (DiscordChoices) -> Unit,
    onDisconnect: () -> Unit,
) = SheetHost(state, "Discord", colors, note = user.orEmpty()) {
    Column(Modifier.verticalScroll(rememberScrollState())) {
        Card(listening, choices)
        Choice("Corner badge", badges, choices.badge, colors, across = 4) { onChoose(choices.copy(badge = it)) }
        Choice("Live progress", progress, choices.progress, colors) { onChoose(choices.copy(progress = it)) }
        Choice("Third line", thirdLines, choices.thirdLine, colors) { onChoose(choices.copy(thirdLine = it)) }
        Choice("Profile buttons", buttons, choices.buttons, colors) { onChoose(choices.copy(buttons = it)) }
        Choice("When paused", listOf(true to "Hide", false to "Keep showing"), choices.hideWhenPaused, colors, across = 2) {
            onChoose(choices.copy(hideWhenPaused = it))
        }
        Text(
            "To keep one book off Discord, press and hold it. Books without a cover online are looked up by title and author with Apple and Open Library.",
            Type.small, Modifier.padding(horizontal = 12.dp, vertical = 14.dp), colors.text.copy(alpha = 0.76f),
        )
        ActionRow(R.drawable.ic_logout, "Disconnect from Discord", null, colors) {
            state.hide()
            onDisconnect()
        }
    }
}

@Composable
private fun <T> Choice(name: String, all: List<Pair<T, String>>, chosen: T, colors: SheetColors, across: Int = 3, onChoose: (T) -> Unit) {
    GroupName(name, colors)
    Tiles(all.map { it.second }, all.indexOfFirst { it.first == chosen }, colors, across) { onChoose(all[it].first) }
}

/** The card as it looks on Discord, with the words Discord is sent. */
@Composable
private fun Card(listening: Listening?, choices: DiscordChoices) {
    val shown = (listening ?: sampleListening).copy(playing = true)
    val says = remember(shown, choices) { discordCard(shown, choices) }
    Column(
        Modifier.fillMaxWidth().background(ground, RoundedCornerShape(22.dp)).padding(10.dp)
            .background(card, RoundedCornerShape(14.dp)).padding(14.dp).semantics(mergeDescendants = true) {},
        Arrangement.spacedBy(12.dp),
    ) {
        Row(Modifier.fillMaxWidth(), Arrangement.SpaceBetween) {
            Text("Listening to Unabridged", Type.caption, color = quiet)
            Text(if (listening == null) "Sample" else "Live", Type.caption, color = quiet)
        }
        Row(horizontalArrangement = Arrangement.spacedBy(14.dp)) {
            Cover(listening?.id, choices.badge)
            Column(Modifier.weight(1f)) {
                Text(shown.title, Type.button, color = words, maxLines = 1)
                Text(says.second, Type.caption, color = quiet, maxLines = 1)
                Text(says.third, Type.caption, color = quiet, maxLines = 1)
                says.clocks?.let { (heard, whole) -> Progress(heard, whole, says.progress) }
            }
        }
        val labels = when (choices.buttons) {
            ButtonStyle.APP_ONLY -> listOf("Get Unabridged")
            ButtonStyle.BOTH -> listOfNotNull("View on Audible".takeIf { shown.audibleUrl != null }, "Get Unabridged")
            ButtonStyle.NONE -> emptyList()
        }
        labels.forEach {
            Box(Modifier.fillMaxWidth().background(button, RoundedCornerShape(8.dp)).padding(vertical = 8.dp), Alignment.Center) {
                Text(it, Type.caption, color = words)
            }
        }
    }
}

@Composable
private fun Cover(bookId: String?, badge: BadgeStyle) = Box {
    if (bookId != null) BookCover(bookId, 8.dp, Modifier.size(72.dp))
    else Box(Modifier.size(72.dp).background(Color(0xFF262033), RoundedCornerShape(8.dp)), Alignment.Center) {
        Icon(R.drawable.ic_library, Color(0xFFFF8A6B), 26.dp)
    }
    val (back, mark) = when (badge) {
        BadgeStyle.DARK -> Color(0xFF1D1C21) to Color(0xFFFBF8F2)
        BadgeStyle.LIGHT -> Color(0xFFFBFAF6) to Color(0xFF1D1C21)
        BadgeStyle.BOOK -> Color(0xFFD63F25) to words
        BadgeStyle.NONE -> return@Box
    }
    Box(Modifier.align(Alignment.BottomEnd).offset(5.dp, 5.dp).size(26.dp).background(card, CircleShape).padding(2.dp).background(back, CircleShape), Alignment.Center) {
        Icon(if (badge == BadgeStyle.BOOK) R.drawable.ic_library else R.drawable.ic_notification, mark, 14.dp)
    }
}

@Composable
private fun Progress(heard: String, whole: String, share: Float) =
    Row(Modifier.padding(top = 6.dp), Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
        val clock = Type.caption.copy(fontFeatureSettings = "tnum")
        Text(heard, clock, color = quiet)
        Box(Modifier.weight(1f).height(4.dp).background(words.copy(alpha = 0.2f), CircleShape)) {
            Spacer(Modifier.fillMaxWidth(share.coerceIn(0.02f, 1f)).fillMaxHeight().background(words, CircleShape))
        }
        Text(whole, clock, color = quiet)
    }
