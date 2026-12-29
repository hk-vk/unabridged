package io.github.hkvk.unabridged.ui.sheet

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.github.hkvk.unabridged.AppUpdate
import io.github.hkvk.unabridged.R
import io.github.hkvk.unabridged.UpdateState
import io.github.hkvk.unabridged.extractUpdateHighlights
import io.github.hkvk.unabridged.theme.Type
import io.github.hkvk.unabridged.ui.kit.QuietButton
import io.github.hkvk.unabridged.ui.kit.SolidButton
import io.github.hkvk.unabridged.ui.kit.Text
import io.github.hkvk.unabridged.ui.loading.WorkingArc

/** Shows what is in an Android update, downloads it with progress, and opens Android's installer automatically. */
@Composable
fun UpdateSheet(state: SheetState, updates: AppUpdate, colors: SheetColors) {
    val context = LocalContext.current
    val haptics = LocalHapticFeedback.current
    val update by updates.state.collectAsStateWithLifecycle()
    var autoInstall by remember { mutableStateOf(false) }

    // Once a download started from this sheet finishes and verifies, launch Android's installer automatically.
    val isReady = update is UpdateState.Ready
    LaunchedEffect(isReady, autoInstall, state.isUp) {
        if (autoInstall && state.isUp && isReady) {
            autoInstall = false
            updates.install(context)
        }
    }

    val info = when (val current = update) {
        is UpdateState.Available -> current.info
        is UpdateState.Downloading -> current.info
        is UpdateState.Ready -> current.info
        is UpdateState.Failed -> current.info
        else -> null
    }
    val highlights = remember(info?.notes) { extractUpdateHighlights(info?.notes) }
    val title = when (update) {
        is UpdateState.Downloading -> "Updating Unabridged"
        is UpdateState.Ready -> "Ready to install"
        is UpdateState.Failed -> "Update didn’t finish"
        else -> "Update available"
    }
    val buttons = colors.forButtons()
    SheetHost(state, title, colors, note = info?.version.orEmpty()) {
        Column(
            Modifier.fillMaxWidth().padding(horizontal = 12.dp),
            Arrangement.spacedBy(14.dp),
        ) {
            if (highlights.isNotEmpty() && update !is UpdateState.Failed) {
                Column(
                    Modifier.fillMaxWidth().weight(1f, fill = false).verticalScroll(rememberScrollState()),
                    Arrangement.spacedBy(8.dp),
                ) {
                    highlights.forEach { line ->
                        Row(horizontalArrangement = Arrangement.spacedBy(10.dp), verticalAlignment = Alignment.Top) {
                            Text("•", Type.body, color = colors.text.copy(alpha = 0.6f))
                            Text(line, Type.body, color = colors.text.copy(alpha = 0.88f))
                        }
                    }
                }
            } else if (update is UpdateState.Available || update is UpdateState.Ready) {
                Text(
                    "A newer version of Unabridged is ready. Your library, downloads and places stay untouched.",
                    Type.body,
                    color = colors.text.copy(alpha = 0.8f),
                )
            }

            when (val current = update) {
                is UpdateState.Available -> {
                    SolidButton("Download & install", colors = buttons, icon = R.drawable.ic_download) {
                        haptics.performHapticFeedback(HapticFeedbackType.Confirm)
                        autoInstall = true
                        updates.download()
                    }
                    QuietButton("Not now", colors = buttons) { state.hide() }
                }
                is UpdateState.Downloading -> {
                    val progress = current.progress
                    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                        if (progress != null) {
                            val pct = (progress * 100).toInt().coerceIn(0, 100)
                            Box(Modifier.fillMaxWidth().height(8.dp).clip(CircleShape).background(colors.track)) {
                                Box(Modifier.fillMaxHeight().fillMaxWidth(progress.coerceIn(0.04f, 1f)).background(colors.chosen, CircleShape))
                            }
                            Text(
                                if (current.verifying) "Verifying signature…" else "Downloading ${current.info.version} · $pct%",
                                Type.small,
                                color = colors.text.copy(alpha = 0.76f),
                            )
                        } else {
                            Row(horizontalArrangement = Arrangement.spacedBy(10.dp), verticalAlignment = Alignment.CenterVertically) {
                                WorkingArc(colors.chosen)
                                Text(
                                    if (current.verifying) "Verifying signature…" else "Downloading ${current.info.version}…",
                                    Type.small,
                                    color = colors.text.copy(alpha = 0.76f),
                                )
                            }
                        }
                    }
                    QuietButton("Keep downloading in background", colors = buttons) { state.hide() }
                }
                is UpdateState.Ready -> {
                    Text(
                        "Verified and ready. Tap below if Android’s installer didn’t open.",
                        Type.small,
                        color = colors.text.copy(alpha = 0.72f),
                    )
                    SolidButton("Install update", colors = buttons, icon = R.drawable.ic_download) {
                        haptics.performHapticFeedback(HapticFeedbackType.Confirm)
                        updates.install(context)
                    }
                    QuietButton("Later", colors = buttons) { state.hide() }
                }
                is UpdateState.Failed -> {
                    Text(current.message, Type.body, color = colors.text.copy(alpha = 0.85f))
                    SolidButton("Try again", colors = buttons) {
                        haptics.performHapticFeedback(HapticFeedbackType.Confirm)
                        if (current.info != null) {
                            autoInstall = true
                            updates.download(current.info)
                        } else {
                            updates.checkNow()
                        }
                    }
                    QuietButton("Close", colors = buttons) { state.hide() }
                }
                UpdateState.Checking -> {
                    Text("Checking for updates…", Type.body, color = colors.text.copy(alpha = 0.76f))
                    QuietButton("Close", colors = buttons) { state.hide() }
                }
                UpdateState.Idle, UpdateState.UpToDate -> {
                    Text("You’re on the latest version.", Type.body, color = colors.text.copy(alpha = 0.76f))
                    QuietButton("Done", colors = buttons) { state.hide() }
                }
            }
        }
    }
}
