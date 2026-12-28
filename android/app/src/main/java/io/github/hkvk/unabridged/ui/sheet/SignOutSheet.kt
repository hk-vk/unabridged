package io.github.hkvk.unabridged.ui.sheet

import androidx.compose.runtime.Composable
import io.github.hkvk.unabridged.R

@Composable
fun SignOutSheet(state: SheetState, colors: SheetColors, onSignOut: () -> Unit) = SheetHost(state, "Sign out of Audible?", colors) {
    ActionRow(R.drawable.ic_account, "Sign out", "Your Audible books leave this app. Books you added yourself stay.", colors) {
        state.hide()
        onSignOut()
    }
    ActionRow(R.drawable.ic_cancel, "Stay signed in", "Keep everything as it is", colors) { state.hide() }
}
