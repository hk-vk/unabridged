package io.github.hkvk.unabridged.ui.settings

import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import android.os.Build
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.input.TextFieldLineLimits
import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.foundation.text.input.rememberTextFieldState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import androidx.core.net.toUri
import io.github.hkvk.unabridged.BuildConfig
import io.github.hkvk.unabridged.R
import io.github.hkvk.unabridged.feedback.Feedback
import io.github.hkvk.unabridged.feedback.Outcome
import io.github.hkvk.unabridged.playback.speedName
import io.github.hkvk.unabridged.theme.LocalPageColors
import io.github.hkvk.unabridged.theme.Type
import io.github.hkvk.unabridged.ui.kit.SolidButton
import io.github.hkvk.unabridged.ui.kit.Text
import kotlinx.coroutines.launch

/** Sends a message to the developer, who alone can read it. */
@Composable
fun FeedbackPage(speed: Float, onSend: suspend (Feedback) -> Outcome<Boolean>, onBack: () -> Unit, inside: PaddingValues) {
    val message = rememberTextFieldState()
    val replyTo = rememberTextFieldState()
    var withDetails by rememberSaveable { mutableStateOf(true) }
    var problem by remember { mutableStateOf<String?>(null) }
    var sending by remember { mutableStateOf(false) }
    var sent by rememberSaveable { mutableStateOf(false) }
    // Whether an answer can reach this phone.
    var answerable by rememberSaveable { mutableStateOf(false) }
    val scope = rememberCoroutineScope()
    // Plain facts, never a book title, a name or an account.
    val details = mapOf(
        "version" to BuildConfig.VERSION_NAME,
        "os" to "Android ${Build.VERSION.RELEASE}, ${Build.MODEL}",
        "arch" to Build.SUPPORTED_ABIS.first(),
        "speed" to speedName(speed),
    )
    Column(Modifier.widthIn(max = 560.dp).fillMaxSize().imePadding().verticalScroll(rememberScrollState()).padding(inside)) {
        SettingsTitle("Send feedback", onBack)
        if (sent) return@Column Sent(answerable, replyTo.text.isNotBlank(), onBack)
        Column(Modifier.padding(horizontal = 20.dp), Arrangement.spacedBy(14.dp)) {
            Field(message, "Feedback message", "What’s working, what isn’t, or what you’d like to see", Modifier.heightIn(min = 160.dp))
            Field(replyTo, "Email address, optional", "Email, only if you’d like a reply there too", isEmail = true)
        }
        Box(Modifier.padding(vertical = 14.dp)) {
            SettingsGroup(null, listOf({
                SwitchRow(R.drawable.ic_more, "Include app details", withDetails, details.values.joinToString(" · ")) { withDetails = !withDetails }
            }))
        }
        Column(Modifier.padding(horizontal = 20.dp), Arrangement.spacedBy(14.dp)) {
            problem?.let { Text(it, Type.body, Modifier.semantics { liveRegion = LiveRegionMode.Polite }, LocalPageColors.current.accent) }
            SolidButton(if (sending) "Sending…" else "Send") {
                if (sending) return@SolidButton
                sending = true
                scope.launch {
                    val outcome = onSend(Feedback(message.text.toString(), replyTo.text.toString(), if (withDetails) details else emptyMap()))
                    sending = false
                    problem = (outcome as? Outcome.Failed)?.problem
                    if (outcome is Outcome.Done) {
                        answerable = outcome.value
                        sent = true
                    }
                }
            }
            Text("It’s read by the developer, and it’s never made public.", Type.small, color = LocalPageColors.current.soft)
        }
    }
}

@Composable
private fun Sent(answerable: Boolean, byEmail: Boolean, onDone: () -> Unit) = Column(Modifier.padding(horizontal = 20.dp), Arrangement.spacedBy(10.dp)) {
    Text("Thank you!", Type.section, Modifier.semantics { heading() })
    Text(
        when {
            answerable -> "Your feedback was sent. It’s read by the developer, and any reply shows up in Settings, under Your feedback. It’s never made public."
            byEmail -> "Your feedback was sent. It’s read by the developer, who may reply by email. It’s never made public."
            else -> "Your feedback was sent. It’s read by the developer, and it’s never made public."
        },
        Type.body, Modifier.padding(bottom = 14.dp).semantics { liveRegion = LiveRegionMode.Polite }, LocalPageColors.current.soft,
    )
    SolidButton("Done", onClick = onDone)
}

@Composable
internal fun Field(text: TextFieldState, name: String, hint: String, modifier: Modifier = Modifier, isEmail: Boolean = false) {
    val colors = LocalPageColors.current
    BasicTextField(
        text,
        Modifier.fillMaxWidth().background(colors.fill, RoundedCornerShape(20.dp)).then(modifier).padding(16.dp).semantics { contentDescription = name },
        textStyle = Type.body.copy(color = colors.ink),
        cursorBrush = SolidColor(colors.accent),
        keyboardOptions = if (isEmail) KeyboardOptions(keyboardType = KeyboardType.Email) else KeyboardOptions(KeyboardCapitalization.Sentences),
        lineLimits = if (isEmail) TextFieldLineLimits.SingleLine else TextFieldLineLimits.Default,
        decorator = { field ->
            Box {
                if (text.text.isEmpty()) Text(hint, Type.body, color = colors.soft)
                field()
            }
        },
    )
}

/** False when there is no browser. */
fun openInBrowser(context: Context, address: String): Boolean = try {
    context.startActivity(Intent(Intent.ACTION_VIEW, address.toUri()))
    true
} catch (_: ActivityNotFoundException) {
    false
}
