package io.github.hkvk.unabridged.ui.welcome

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.unit.dp
import io.github.hkvk.unabridged.R
import io.github.hkvk.unabridged.audible.Store
import io.github.hkvk.unabridged.theme.LocalPageColors
import io.github.hkvk.unabridged.theme.Type
import io.github.hkvk.unabridged.ui.kit.Icon
import io.github.hkvk.unabridged.ui.kit.Text
import io.github.hkvk.unabridged.ui.kit.pressable

/** The store as a line that is right for most, and opens into the others. */
@Composable
fun StoreLine(stores: List<Store>, chosen: Store, open: Boolean, onOpen: (Boolean) -> Unit, onChoose: (Store) -> Unit) = Column {
    val colors = LocalPageColors.current
    Row(
        Modifier.fillMaxWidth().pressable(pressedScale = 0.98f) { onOpen(!open) }
            .semantics { stateDescription = if (open) "Expanded" else "Collapsed" }.heightIn(min = 48.dp),
        Arrangement.spacedBy(12.dp),
        Alignment.CenterVertically,
    ) {
        Text("Audible store: ${chosen.name}", Type.body, Modifier.weight(1f))
        Text(if (open) "Close" else "Change", Type.button, color = colors.accent)
    }
    Unfolding(open) {
        Column {
            stores.forEach { store ->
                StoreRow(store, store == chosen) {
                    onChoose(store)
                    onOpen(false)
                }
            }
        }
    }
}

@Composable
private fun StoreRow(store: Store, chosen: Boolean, onChoose: () -> Unit) = Row(
    Modifier.fillMaxWidth().pressable(role = Role.RadioButton, pressedScale = 0.98f, onClick = onChoose)
        .semantics { selected = chosen }.heightIn(min = 48.dp),
    Arrangement.SpaceBetween,
    Alignment.CenterVertically,
) {
    val colors = LocalPageColors.current
    Text(store.name, Type.button, color = if (chosen) colors.accent else colors.ink)
    if (chosen) Icon(R.drawable.ic_tick, colors.accent, 22.dp)
}
