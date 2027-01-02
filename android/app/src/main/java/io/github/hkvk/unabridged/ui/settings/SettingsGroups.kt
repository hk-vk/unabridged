package io.github.hkvk.unabridged.ui.settings

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import io.github.hkvk.unabridged.Appearance
import io.github.hkvk.unabridged.R
import io.github.hkvk.unabridged.TrackButtons
import io.github.hkvk.unabridged.UpdateState
import io.github.hkvk.unabridged.audible.Account
import io.github.hkvk.unabridged.audible.SoundQuality
import io.github.hkvk.unabridged.readalong.NameEnrichment
import io.github.hkvk.unabridged.readalong.READING_SIZES
import io.github.hkvk.unabridged.readalong.ReadingLook
import io.github.hkvk.unabridged.theme.Accent
import io.github.hkvk.unabridged.theme.LocalPageColors
import io.github.hkvk.unabridged.theme.Type
import io.github.hkvk.unabridged.theme.wearing
import io.github.hkvk.unabridged.ui.kit.ChoiceButton
import io.github.hkvk.unabridged.ui.kit.Icon
import io.github.hkvk.unabridged.ui.kit.IconButton
import io.github.hkvk.unabridged.ui.kit.LetterButton
import io.github.hkvk.unabridged.ui.kit.Text
import io.github.hkvk.unabridged.ui.kit.pressable
import io.github.hkvk.unabridged.ui.readalong.textStyle

@Composable
fun AccountGroup(account: Account, signedOutByAudible: Boolean, onSignIn: () -> Unit, onSignInAgain: () -> Unit, onSignOut: () -> Unit) {
    val rows = buildList<@Composable () -> Unit> {
        when (account) {
            Account.Loading -> add { RowFrame(R.drawable.ic_account, "Your Audible account", "One moment", null) {} }
            Account.SignedOut -> add {
                SettingsRow(R.drawable.ic_account, "Sign in to Audible", note = "See the books you own beside your own files", onClick = onSignIn)
            }
            is Account.SignedIn -> {
                add { Who(account) }
                if (signedOutByAudible) add {
                    SettingsRow(R.drawable.ic_account, "Sign in again", note = "Audible signed you out, so it sends no new books", onClick = onSignInAgain)
                }
                add { SettingsRow(R.drawable.ic_logout, "Sign out", onClick = onSignOut) }
            }
        }
    }
    SettingsGroup(null, rows)
}

/** A switch for each connected library, or nothing without one. [audible] and [abs] are null when not connected. */
@Composable
fun SyncGroup(audible: Boolean?, onAudible: (Boolean) -> Unit, abs: Boolean?, onAbs: (Boolean) -> Unit) {
    val rows = buildList<@Composable () -> Unit> {
        if (audible != null) add {
            SwitchRow(R.drawable.ic_headphones, "Audible", audible, syncNote("Audible", audible, "Your place, finished books and listening time")) {
                onAudible(!audible)
            }
        }
        if (abs != null) add {
            SwitchRow(R.drawable.ic_audiobookshelf, "Audiobookshelf", abs, syncNote("Audiobookshelf", abs, "Your place, finished books, bookmarks and listening time")) {
                onAbs(!abs)
            }
        }
    }
    if (rows.isNotEmpty()) SettingsGroup("Sync", rows)
}

private fun syncNote(name: String, on: Boolean, shared: String) =
    if (on) "$shared are shared with your other devices"
    else "Off. Listening stays on this phone, and nothing changes on $name"

@Composable
private fun Who(account: Account.SignedIn) = Row(
    Modifier.fillMaxWidth().heightIn(min = 76.dp).padding(horizontal = 16.dp, vertical = 9.dp).semantics(mergeDescendants = true) {},
    Arrangement.spacedBy(14.dp),
    Alignment.CenterVertically,
) {
    val colors = LocalPageColors.current
    Box(Modifier.size(46.dp).background(colors.accent, CircleShape).clearAndSetSemantics {}, Alignment.Center) {
        val initial = account.name?.trim()?.firstOrNull()?.uppercase()
        if (initial == null) Icon(R.drawable.ic_account, colors.page, 24.dp)
        else Text(initial, Type.section.copy(fontSize = (20 / LocalDensity.current.fontScale).sp), color = colors.page)
    }
    Column {
        Text(account.name ?: "Your Audible account", Type.button)
        Text("Audible ${account.store.name}", Type.caption, color = colors.soft)
    }
}

@Composable
fun AppearanceGroup(chosen: Appearance, onChoose: (Appearance) -> Unit, icon: Appearance, onIcon: (Appearance) -> Unit, accent: Accent, onAccent: (Accent) -> Unit) = SettingsGroup("Appearance", listOf(
    { LightOrDark("Pages", chosen, onChoose) },
    { LightOrDark("App icon", icon, onIcon) },
    { Accents(accent, onAccent) },
), lineStart = 16.dp)

@Composable
private fun Accents(chosen: Accent, onChoose: (Accent) -> Unit) = Column(Modifier.fillMaxWidth().padding(start = 16.dp, end = 10.dp, top = 12.dp, bottom = 6.dp)) {
    val colors = LocalPageColors.current
    val haptics = LocalHapticFeedback.current
    Row(Modifier.fillMaxWidth().padding(end = 6.dp), Arrangement.SpaceBetween) {
        Text("Accent", Type.button)
        Text(chosen.name, Type.body, color = colors.soft)
    }
    Row(Modifier.offset(x = (-8).dp)) {
        Accent.entries.forEach { accent ->
            val color = colors.wearing(accent).accent
            Box(
                Modifier.pressable(accent.name, role = Role.RadioButton) {
                    if (accent != chosen) haptics.performHapticFeedback(HapticFeedbackType.SegmentTick)
                    onChoose(accent)
                }.semantics { selected = accent == chosen }.size(52.dp)
                    .padding(8.dp).then(if (accent == chosen) Modifier.border(2.dp, color, CircleShape) else Modifier).padding(5.dp)
                    .background(color, CircleShape),
            )
        }
    }
}

@Composable
private fun LightOrDark(label: String, chosen: Appearance, onChoose: (Appearance) -> Unit) =
    Column(Modifier.fillMaxWidth().padding(start = 10.dp, end = 10.dp, top = 12.dp, bottom = 10.dp), Arrangement.spacedBy(8.dp)) {
        Text(label, Type.button, Modifier.padding(horizontal = 6.dp))
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Appearance.entries.forEach { choice -> ChoiceButton(choice.name, choice == chosen, Modifier.weight(1f)) { onChoose(choice) } }
        }
    }

@Composable
fun PlaybackGroup(chosen: TrackButtons, onChoose: (TrackButtons) -> Unit) = SettingsGroup("Playback", listOf {
    Column(Modifier.fillMaxWidth().padding(start = 10.dp, end = 10.dp, top = 12.dp, bottom = 10.dp), Arrangement.spacedBy(8.dp)) {
        Column(Modifier.padding(horizontal = 6.dp)) {
            Text("Headphone buttons", Type.button)
            Text("Next and previous, on headphones and in the car", Type.caption, color = LocalPageColors.current.soft)
        }
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            TrackButtons.entries.forEach { choice -> ChoiceButton(choice.label, choice == chosen, Modifier.weight(1f)) { onChoose(choice) } }
        }
    }
})

/** [speech] has the rows for the languages it reads. */
@Composable
fun ReadAlongGroup(
    look: ReadingLook,
    onLook: (ReadingLook) -> Unit,
    onFont: () -> Unit,
    nameEnrichment: NameEnrichment,
    onNameEnrichment: (NameEnrichment) -> Unit,
    speech: List<@Composable () -> Unit>,
) {
    val rows = buildList<@Composable () -> Unit> {
        add {
            Column {
                Sample(look)
                SettingsRow(R.drawable.ic_library, "Font", look.font.label, onClick = onFont)
            }
        }
        add {
            RowFrame(R.drawable.ic_chapters, "Text size", null, null) {
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    LetterButton("Smaller text", 15f, look.size > 0) { onLook(look.copy(size = look.size - 1)) }
                    LetterButton("Larger text", 22f, look.size < READING_SIZES.lastIndex) { onLook(look.copy(size = look.size + 1)) }
                }
            }
        }
        add { NameEnrichmentRow(nameEnrichment, onNameEnrichment) }
        addAll(speech)
    }
    SettingsGroup("Read along", rows)
}

@Composable
private fun NameEnrichmentRow(chosen: NameEnrichment, onChoose: (NameEnrichment) -> Unit) =
    Column(Modifier.fillMaxWidth().padding(start = 10.dp, end = 10.dp, top = 12.dp, bottom = 10.dp), Arrangement.spacedBy(8.dp)) {
        val colors = LocalPageColors.current
        Column(Modifier.padding(horizontal = 6.dp), Arrangement.spacedBy(2.dp)) {
            Row(
                Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(8.dp, Alignment.Start),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text("Book names & spelling", Type.button, Modifier.weight(1f))
                Text(
                    if (chosen == NameEnrichment.Online) "Recommended" else "Online recommended",
                    Type.caption,
                    color = if (chosen == NameEnrichment.Online) colors.accent else colors.soft,
                )
            }
            val note = when (chosen) {
                NameEnrichment.Off -> "Raw speech recognition only"
                NameEnrichment.Device -> "Uses book details on this phone, never goes online"
                NameEnrichment.Online -> "Looks up cast & place names once (~2 KB, cached); uses phone details when offline"
            }
            Text(note, Type.caption, color = colors.soft)
        }
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            NameEnrichment.entries.forEach { choice ->
                ChoiceButton(choice.label, choice == chosen, Modifier.weight(1f)) { onChoose(choice) }
            }
        }
    }

/** Shows the choices at work, so it is nothing for a screen reader. */
@Composable
private fun Sample(look: ReadingLook) {
    val colors = LocalPageColors.current
    val words = buildAnnotatedString {
        withStyle(SpanStyle(colors.soft)) { append("The night was quiet along the ridge, ") }
        withStyle(SpanStyle(colors.ink)) { append("and still she did not hurry.") }
    }
    BasicText(words, Modifier.padding(start = 20.dp, end = 20.dp, top = 20.dp, bottom = 9.dp).clearAndSetSemantics {}, look.textStyle())
}

/** [kept] sums up the books on this phone, or is null when there are none. */
@Composable
fun DownloadsGroup(
    wifiOnly: Boolean,
    onWifiOnly: (Boolean) -> Unit,
    quality: SoundQuality,
    onQuality: () -> Unit,
    kept: String?,
    showQuality: Boolean = true,
    onKept: () -> Unit,
) = SettingsGroup(
    "Downloads",
    buildList {
        add { SwitchRow(R.drawable.ic_wifi, "Only on Wi-Fi", wifiOnly) { onWifiOnly(!wifiOnly) } }
        if (showQuality) add { SettingsRow(R.drawable.ic_headphones, "Sound quality", quality.name, onClick = onQuality) }
        add { SettingsRow(R.drawable.ic_download, "Downloaded books", kept ?: "None", onClick = onKept) }
    },
)

/** The phone itself holds the switch for the sleep timer, so that row leads there. */
@Composable
fun NotificationsGroup(sleepTimer: Boolean, onSleepTimer: () -> Unit) = SettingsGroup("Notifications", listOf(
    { SwitchRow(R.drawable.ic_moon, "Sleep timer in the status bar", sleepTimer, "Opens your phone’s settings", onSleepTimer) },
))

@Composable
fun AboutGroup(
    version: String,
    hasNews: Boolean,
    onWhatsNew: () -> Unit,
    onWebsite: () -> Unit,
    onFeedback: () -> Unit,
    onSupport: () -> Unit,
    onLicences: () -> Unit,
    update: UpdateState = UpdateState.Idle,
    onUpdate: () -> Unit = {},
    /** How many conversations there are, and how many hold a new reply. */
    conversations: Int = 0,
    unread: Int = 0,
    onConversations: () -> Unit = {},
) = SettingsGroup("About", listOfNotNull(
    { SettingsRow(R.drawable.ic_clock, "What’s new", version, note = if (hasNews) "Updated since you last looked" else null, onClick = onWhatsNew) },
    { UpdateRow(version, update, onUpdate) },
    { SettingsRow(R.drawable.ic_explore, "Website", "unabridged.cc", onClick = onWebsite) },
    { SettingsRow(R.drawable.ic_message, "Send feedback", onClick = onFeedback) },
    if (conversations == 0) null else ({ YourFeedbackRow(conversations, unread, onConversations) }),
    { SettingsRow(R.drawable.ic_heart, "Support Unabridged", onClick = onSupport) },
    { SettingsRow(R.drawable.ic_chapters, "Licences", onClick = onLicences) },
))

@Composable
private fun YourFeedbackRow(conversations: Int, unread: Int, onClick: () -> Unit) {
    val news = when (unread) {
        0 -> null
        1 -> "1 new reply"
        else -> "$unread new replies"
    }
    val count = if (news == null) "$conversations" else null
    RowFrame(R.drawable.ic_chapters, "Your feedback", news, count, Modifier.pressable(pressedScale = 0.98f, onClick = onClick)) {
        // The words beside it already say so.
        if (news != null) NewDot(Modifier.clearAndSetSemantics {})
        Icon(R.drawable.ic_chevron_down, LocalPageColors.current.soft, 16.dp, Modifier.rotate(-90f))
    }
}

@Composable
private fun UpdateRow(version: String, state: UpdateState, onClick: () -> Unit) = when (state) {
    UpdateState.Idle -> SettingsRow(R.drawable.ic_download, "Check for updates", onClick = onClick)
    UpdateState.Checking -> RowFrame(R.drawable.ic_download, "Checking for updates", null, null) {}
    UpdateState.UpToDate -> SettingsRow(R.drawable.ic_tick, "Up to date", version, onClick = onClick)
    is UpdateState.Available -> SettingsRow(R.drawable.ic_download, "Update available", state.info.version, "Tap to view and update", onClick = onClick)
    is UpdateState.Downloading -> {
        val status = when {
            state.verifying -> "Verifying…"
            state.progress != null -> "${(state.progress * 100).toInt()}%"
            else -> "…"
        }
        SettingsRow(R.drawable.ic_download, "Downloading ${state.info.version}", status, onClick = onClick)
    }
    is UpdateState.Ready -> SettingsRow(R.drawable.ic_download, "Install update", state.info.version, "Verified · tap to install", onClick = onClick)
    is UpdateState.Failed -> SettingsRow(R.drawable.ic_download, if (state.info != null) "Update didn’t finish" else "Check for updates", note = state.message, onClick = onClick)
}

/** Promoted at the top of Settings when an update is pending, with an × button to dismiss until a newer version ships. */
@Composable
fun UpdateBanner(state: UpdateState, onClick: () -> Unit, onDismiss: () -> Unit) {
    val colors = LocalPageColors.current
    val haptics = LocalHapticFeedback.current
    val (title, subtitle, trailingText, canDismiss) = when (state) {
        is UpdateState.Available -> UpdateBannerText("Update available · ${state.info.version}", "See what’s new and update", null, canDismiss = true)
        is UpdateState.Downloading -> UpdateBannerText(
            "Downloading ${state.info.version}",
            if (state.verifying) "Verifying signature…" else "Verifying once finished",
            if (state.verifying) "…" else state.progress?.let { "${(it * 100).toInt()}%" },
            canDismiss = false,
        )
        is UpdateState.Ready -> UpdateBannerText("Ready to install · ${state.info.version}", "Verified · tap to install", null, canDismiss = true)
        is UpdateState.Failed -> {
            val info = state.info ?: return
            UpdateBannerText("Update didn’t finish · ${info.version}", state.message, null, canDismiss = false)
        }
        else -> return
    }
    Row(
        Modifier.padding(start = 16.dp, end = 16.dp, bottom = 14.dp)
            .fillMaxWidth()
            .pressable(pressedScale = 0.98f, onClick = onClick)
            .clip(RoundedCornerShape(24.dp))
            .background(colors.fill)
            .border(1.dp, colors.hairline, RoundedCornerShape(24.dp))
            .heightIn(min = 64.dp)
            .padding(start = 16.dp, end = if (canDismiss) 6.dp else 16.dp, top = 10.dp, bottom = 10.dp),
        Arrangement.spacedBy(12.dp),
        Alignment.CenterVertically,
    ) {
        Box(Modifier.size(28.dp), Alignment.Center) {
            Icon(R.drawable.ic_download, colors.accent, 22.dp)
            if (canDismiss) {
                Box(
                    Modifier.align(Alignment.TopEnd)
                        .size(9.dp)
                        .background(Color(0xFFE5484D), CircleShape)
                        .border(1.5.dp, colors.fill, CircleShape),
                )
            }
        }
        Column(Modifier.weight(1f)) {
            Text(title, Type.button)
            Text(subtitle, Type.caption, color = colors.soft)
        }
        if (trailingText != null) {
            Text(trailingText, Type.body, color = colors.soft)
        }
        if (canDismiss) {
            IconButton(
                R.drawable.ic_cancel,
                "Dismiss update",
                colors.soft,
                onClick = {
                    haptics.performHapticFeedback(HapticFeedbackType.SegmentTick)
                    onDismiss()
                },
                size = 48.dp,
                iconSize = 16.dp,
            )
        }
    }
}

private data class UpdateBannerText(
    val title: String,
    val subtitle: String,
    val trailingText: String?,
    val canDismiss: Boolean,
)
