package io.github.hkvk.unabridged.ui.settings

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.disabled
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import io.github.hkvk.unabridged.Appearance
import io.github.hkvk.unabridged.R
import io.github.hkvk.unabridged.audible.Account
import io.github.hkvk.unabridged.audible.SoundQuality
import io.github.hkvk.unabridged.readalong.READING_SIZES
import io.github.hkvk.unabridged.readalong.ReadingLook
import io.github.hkvk.unabridged.theme.LocalPageColors
import io.github.hkvk.unabridged.theme.Type
import io.github.hkvk.unabridged.ui.kit.Icon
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
fun AppearanceGroup(chosen: Appearance, onChoose: (Appearance) -> Unit) = SettingsGroup("Appearance", listOf({
    val colors = LocalPageColors.current
    Row(Modifier.fillMaxWidth().padding(5.dp)) {
        Appearance.entries.forEach { choice ->
            val isChosen = choice == chosen
            Box(
                Modifier.weight(1f).pressable(role = Role.RadioButton) { onChoose(choice) }
                    .semantics { selected = isChosen }
                    .then(if (isChosen) Modifier.background(colors.solid, RoundedCornerShape(19.dp)) else Modifier)
                    .heightIn(min = 48.dp),
                Alignment.Center,
            ) { Text(choice.name, Type.button, color = if (isChosen) colors.onSolid else colors.ink) }
        }
    }
}))

/** [speech] has a row for each speech model on this phone. */
@Composable
fun ReadAlongGroup(look: ReadingLook, onLook: (ReadingLook) -> Unit, onFont: () -> Unit, speech: List<@Composable () -> Unit>) {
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
                    SizeButton("Smaller text", 15f, look.size > 0) { onLook(look.copy(size = look.size - 1)) }
                    SizeButton("Larger text", 22f, look.size < READING_SIZES.lastIndex) { onLook(look.copy(size = look.size + 1)) }
                }
            }
        }
        addAll(speech)
    }
    SettingsGroup("Read along", rows)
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

@Composable
private fun SizeButton(label: String, size: Float, enabled: Boolean, onClick: () -> Unit) = Box(
    (if (enabled) Modifier.pressable(label, onClick = onClick) else Modifier.semantics { contentDescription = label; disabled() })
        .graphicsLayer { alpha = if (enabled) 1f else 0.4f }
        .size(48.dp).background(LocalPageColors.current.fill, RoundedCornerShape(14.dp)),
    Alignment.Center,
) { Text("A", Type.section.copy(fontSize = (size / LocalDensity.current.fontScale).sp)) }

/** [kept] sums up the books on this phone, or is null when there are none. */
@Composable
fun DownloadsGroup(
    wifiOnly: Boolean,
    onWifiOnly: (Boolean) -> Unit,
    quality: SoundQuality,
    onQuality: () -> Unit,
    kept: String?,
    onKept: () -> Unit,
) = SettingsGroup("Downloads", listOf(
    { SwitchRow(R.drawable.ic_wifi, "Only on Wi-Fi", wifiOnly) { onWifiOnly(!wifiOnly) } },
    { SettingsRow(R.drawable.ic_headphones, "Sound quality", quality.name, onClick = onQuality) },
    { SettingsRow(R.drawable.ic_download, "Downloaded books", kept ?: "None", onClick = onKept) },
))

/** The phone itself holds the switch for the sleep timer, so that row leads there. */
@Composable
fun NotificationsGroup(sleepTimer: Boolean, playing: Boolean, onSleepTimer: () -> Unit, onPlaying: () -> Unit) = SettingsGroup("Notifications", listOf(
    { SwitchRow(R.drawable.ic_moon, "Sleep timer in the status bar", sleepTimer, "Opens your phone’s settings", onSleepTimer) },
    { SwitchRow(R.drawable.ic_headphones, "Playing book in the status bar", playing, onClick = onPlaying) },
))

@Composable
fun AboutGroup(version: String, onWhatsNew: () -> Unit, onFeedback: () -> Unit, onSupport: () -> Unit, onLicences: () -> Unit) = SettingsGroup("About", listOf(
    { SettingsRow(R.drawable.ic_clock, "What’s new", version, onClick = onWhatsNew) },
    { SettingsRow(R.drawable.ic_more, "Send feedback", onClick = onFeedback) },
    { SettingsRow(R.drawable.ic_heart, "Support Unabridged", onClick = onSupport) },
    { SettingsRow(R.drawable.ic_chapters, "Licences", onClick = onLicences) },
))
