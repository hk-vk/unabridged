package io.github.hkvk.unabridged.ui.settings

import android.content.res.AssetManager
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import io.github.hkvk.unabridged.R
import io.github.hkvk.unabridged.theme.LocalPageColors
import io.github.hkvk.unabridged.theme.Type
import io.github.hkvk.unabridged.ui.kit.Icon
import io.github.hkvk.unabridged.ui.kit.Text
import io.github.hkvk.unabridged.ui.kit.pressable
import io.github.hkvk.unabridged.ui.sheet.COFFEE_URL
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

@Composable
fun WhatsNewPage(assets: AssetManager, onBack: () -> Unit, onFeedback: () -> Unit, inside: PaddingValues) {
    val context = LocalContext.current
    val release by produceState<Release?>(null) { value = withContext(Dispatchers.IO) { readWhatsNew(assets) } }
    val soft = LocalPageColors.current.soft
    Column(Modifier.fillMaxSize(), horizontalAlignment = Alignment.CenterHorizontally) {
        LazyColumn(
            Modifier.weight(1f).widthIn(max = 560.dp).fillMaxWidth(),
            contentPadding = PaddingValues(top = inside.calculateTopPadding(), bottom = 24.dp),
        ) {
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
        SupportLine(Modifier.padding(bottom = inside.calculateBottomPadding() - 16.dp)) { openInBrowser(context, COFFEE_URL) }
    }
}

/** Stays below the list, so it is seen without scrolling and never comes before the news. */
@Composable
private fun SupportLine(modifier: Modifier, onCoffee: () -> Unit) {
    val colors = LocalPageColors.current
    Box(Modifier.fillMaxWidth().height(1.dp).background(colors.hairline))
    Row(
        modifier.widthIn(max = 560.dp).fillMaxWidth().padding(horizontal = 20.dp),
        Arrangement.spacedBy(16.dp),
        Alignment.CenterVertically,
    ) {
        Text("Enjoying Unabridged?", Type.body, Modifier.weight(1f), colors.soft)
        Row(
            Modifier.pressable(onClick = onCoffee).heightIn(min = 52.dp),
            Arrangement.spacedBy(8.dp),
            Alignment.CenterVertically,
        ) {
            Icon(R.drawable.ic_coffee, colors.accent, 20.dp)
            Text("Buy me a coffee", Type.button, color = colors.accent)
        }
    }
}
