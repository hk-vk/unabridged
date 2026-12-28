package io.github.hkvk.unabridged.ui.welcome

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalClipboard
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.unit.dp
import io.github.hkvk.unabridged.theme.LocalPageColors
import io.github.hkvk.unabridged.theme.Type
import io.github.hkvk.unabridged.ui.kit.Text
import io.github.hkvk.unabridged.ui.kit.pressable
import io.github.hkvk.unabridged.ui.pages.QuietButton
import kotlinx.coroutines.launch

/** The way back from a browser that has no button for it. Reads the clipboard only when asked to. */
@Composable
fun PasteAddress(onAddress: (String) -> Unit) = Column {
    val colors = LocalPageColors.current
    val clipboard = LocalClipboard.current
    val scope = rememberCoroutineScope()
    var open by rememberSaveable { mutableStateOf(false) }
    var nothingCopied by rememberSaveable { mutableStateOf(false) }
    Box(
        Modifier.fillMaxWidth().pressable(pressedScale = 0.98f) { open = !open }
            .semantics { stateDescription = if (open) "Expanded" else "Collapsed" }.heightIn(min = 48.dp),
        Alignment.CenterStart,
    ) { Text("Don’t see “Page not found?”", Type.button, color = colors.accent) }
    Unfolding(open) {
        Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
            Text("Copy the address of the page that can’t be found, then paste it here.", Type.body, color = colors.soft)
            QuietButton("Paste address") {
                scope.launch {
                    val copied = clipboard.getClipEntry()?.clipData?.takeIf { it.itemCount > 0 }?.getItemAt(0)
                    val address = (copied?.text ?: copied?.uri)?.toString()?.trim().orEmpty()
                    nothingCopied = !address.startsWith("https://")
                    if (!nothingCopied) onAddress(address)
                }
            }
            if (nothingCopied) {
                Text(
                    "There is no web address to paste. Copy it in your browser first.",
                    Type.body,
                    Modifier.semantics { liveRegion = LiveRegionMode.Polite },
                    colors.accent,
                )
            }
        }
    }
}
