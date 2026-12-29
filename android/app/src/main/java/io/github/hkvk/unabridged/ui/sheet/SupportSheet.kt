package io.github.hkvk.unabridged.ui.sheet

import androidx.compose.runtime.Composable
import androidx.compose.ui.platform.LocalContext
import io.github.hkvk.unabridged.R
import io.github.hkvk.unabridged.ui.settings.openInBrowser

private const val COFFEE_URL = "https://buymeacoffee.com/hkvk"
private const val SPONSOR_URL = "https://github.com/sponsors/hk-vk"

@Composable
fun SupportSheet(state: SheetState, colors: SheetColors) {
    val context = LocalContext.current
    fun open(address: String) {
        state.hide()
        openInBrowser(context, address)
    }
    SheetHost(state, "Support Unabridged", colors) {
        ActionRow(R.drawable.ic_coffee, "Buy me a coffee", null, colors) { open(COFFEE_URL) }
        ActionRow(R.drawable.ic_heart, "Sponsor on GitHub", null, colors) { open(SPONSOR_URL) }
    }
}
