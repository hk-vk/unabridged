package io.github.hkvk.unabridged.ui.sheet

import androidx.compose.runtime.Composable
import io.github.hkvk.unabridged.R

@Composable
fun RemoveDownloadSheet(state: SheetState, title: String, colors: SheetColors, onRemove: () -> Unit) = SheetHost(state, "Remove this download?", colors) {
    ActionRow(R.drawable.ic_delete, "Remove download", "$title stays in your Audible library, with your place and bookmarks", colors) {
        state.hide()
        onRemove()
    }
    ActionRow(R.drawable.ic_cancel, "Keep it", null, colors) { state.hide() }
}

@Composable
fun RemoveAllDownloadsSheet(state: SheetState, colors: SheetColors, onRemove: () -> Unit) = SheetHost(state, "Remove all downloads?", colors) {
    ActionRow(R.drawable.ic_delete, "Remove all", "The books stay in your Audible library, with your places and bookmarks", colors) {
        state.hide()
        onRemove()
    }
    ActionRow(R.drawable.ic_cancel, "Keep them", null, colors) { state.hide() }
}
