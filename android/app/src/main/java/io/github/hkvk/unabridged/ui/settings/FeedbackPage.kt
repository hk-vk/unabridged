package io.github.hkvk.unabridged.ui.settings

import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import android.os.Build
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.input.rememberTextFieldState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.toggleableState
import androidx.compose.ui.state.ToggleableState
import androidx.compose.ui.unit.dp
import androidx.core.net.toUri
import io.github.hkvk.unabridged.BuildConfig
import io.github.hkvk.unabridged.R
import io.github.hkvk.unabridged.playback.speedName
import io.github.hkvk.unabridged.theme.LocalPageColors
import io.github.hkvk.unabridged.theme.Type
import io.github.hkvk.unabridged.ui.kit.Icon
import io.github.hkvk.unabridged.ui.kit.Text
import io.github.hkvk.unabridged.ui.kit.pressable
import io.github.hkvk.unabridged.ui.pages.SolidButton

/** Writes a message here, and hands it to the browser to be sent from there. */
@Composable
fun FeedbackPage(speed: Float, onBack: () -> Unit, inside: PaddingValues) {
    val context = LocalContext.current
    val colors = LocalPageColors.current
    val message = rememberTextFieldState()
    var withDetails by rememberSaveable { mutableStateOf(true) }
    var problem by remember { mutableStateOf<String?>(null) }
    // Plain facts, never a book title, a name or an account.
    val details = listOf("Unabridged ${BuildConfig.VERSION_NAME}", "Android ${Build.VERSION.RELEASE}", Build.MODEL, speedName(speed))
    Column(Modifier.widthIn(max = 560.dp).fillMaxSize().imePadding().verticalScroll(rememberScrollState()).padding(inside)) {
        SettingsTitle("Send feedback", onBack)
        Column(Modifier.padding(horizontal = 20.dp), Arrangement.spacedBy(14.dp)) {
            BasicTextField(
                message,
                Modifier.fillMaxWidth().background(colors.fill, RoundedCornerShape(20.dp)).heightIn(min = 160.dp).padding(16.dp)
                    .semantics { contentDescription = "Feedback message" },
                textStyle = Type.body.copy(color = colors.ink),
                cursorBrush = SolidColor(colors.accent),
                decorator = { field ->
                    if (message.text.isEmpty()) Text("What’s working, what isn’t, or what you’d like to see", Type.body, color = colors.soft)
                    field()
                },
            )
            DetailsChoice(withDetails, details.joinToString(" · ")) { withDetails = !withDetails }
            problem?.let { Text(it, Type.body, Modifier.semantics { liveRegion = LiveRegionMode.Polite }, colors.accent) }
            SolidButton("Continue in browser") {
                val text = message.text.toString()
                val shared = if (withDetails) details else emptyList()
                problem = feedbackProblem(text, shared)
                    ?: if (openInBrowser(context, feedbackAddress(text, shared))) null else "Sending feedback needs a web browser on this phone."
            }
            Text(
                "It opens as a new issue on GitHub, where you can read it over before you send it. You need a GitHub account, and anyone can read what you post there.",
                Type.small, color = colors.soft,
            )
        }
    }
}

@Composable
private fun DetailsChoice(on: Boolean, details: String, onToggle: () -> Unit) = Row(
    Modifier.fillMaxWidth().pressable(role = Role.Checkbox, pressedScale = 0.98f, onClick = onToggle)
        .semantics { toggleableState = ToggleableState(on) }.heightIn(min = 56.dp),
    Arrangement.spacedBy(14.dp),
    Alignment.CenterVertically,
) {
    val colors = LocalPageColors.current
    Column(Modifier.weight(1f)) {
        Text("Include app details", Type.button)
        Text(details, Type.small, color = colors.soft)
    }
    Icon(if (on) R.drawable.ic_tick else R.drawable.ic_cancel, if (on) colors.accent else colors.soft, 22.dp)
}

private fun openInBrowser(context: Context, address: String): Boolean = try {
    context.startActivity(Intent(Intent.ACTION_VIEW, address.toUri()))
    true
} catch (_: ActivityNotFoundException) {
    false
}
