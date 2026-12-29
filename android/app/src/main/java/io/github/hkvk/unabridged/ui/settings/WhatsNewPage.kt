package io.github.hkvk.unabridged.ui.settings

import android.content.res.AssetManager
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import io.github.hkvk.unabridged.R
import io.github.hkvk.unabridged.theme.LocalPageColors
import io.github.hkvk.unabridged.theme.Type
import io.github.hkvk.unabridged.ui.kit.Text
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

@Composable
fun WhatsNewPage(assets: AssetManager, onBack: () -> Unit, onFeedback: () -> Unit, inside: PaddingValues) {
    val context = LocalContext.current
    val release by produceState<Release?>(null) { value = withContext(Dispatchers.IO) { readWhatsNew(assets) } }
    val soft = LocalPageColors.current.soft
    LazyColumn(Modifier.widthIn(max = 560.dp).fillMaxSize(), contentPadding = inside) {
        item { SettingsTitle("What’s new", onBack) }
        val shown = release ?: return@LazyColumn
        item { Text("Unabridged ${shown.version}", Type.small, Modifier.padding(start = 20.dp, end = 20.dp, bottom = 8.dp), soft) }
        items(shown.changes) { change ->
            Column(Modifier.padding(horizontal = 20.dp, vertical = 10.dp), Arrangement.spacedBy(3.dp)) {
                if (change.title != null) Text(change.title, Type.button)
                Text(change.body, Type.body, color = soft)
            }
        }
        item {
            SettingsGroup(null, listOf(
                { SettingsRow(R.drawable.ic_explore, "Full changelog", "unabridged.cc", onClick = { openInBrowser(context, "https://unabridged.cc/changelog#android") }) },
                { SettingsRow(R.drawable.ic_message, "Send feedback", onClick = onFeedback) },
            ))
        }
    }
}
