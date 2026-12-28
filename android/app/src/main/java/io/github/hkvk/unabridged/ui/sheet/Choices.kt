package io.github.hkvk.unabridged.ui.sheet

import androidx.annotation.DrawableRes
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import io.github.hkvk.unabridged.R
import io.github.hkvk.unabridged.theme.Type
import io.github.hkvk.unabridged.ui.kit.Icon
import io.github.hkvk.unabridged.ui.kit.IconButton
import io.github.hkvk.unabridged.ui.kit.Text
import io.github.hkvk.unabridged.ui.kit.pressable

/** Big tiles, three to a row, with the current choice filled in. */
@Composable
fun Tiles(labels: List<String>, chosen: Int, colors: SheetColors, onChoose: (Int) -> Unit) =
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        val rows = labels.indices.chunked(3)
        rows.forEach { row ->
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                row.forEach { index ->
                    val isChosen = index == chosen
                    Box(
                        Modifier.weight(1f).pressable(role = Role.RadioButton) { onChoose(index) }
                            .semantics { selected = isChosen }
                            .background(if (isChosen) colors.chosen else colors.fill, RoundedCornerShape(20.dp))
                            .heightIn(min = 60.dp),
                        Alignment.Center,
                    ) {
                        val weight = if (isChosen) FontWeight.SemiBold else FontWeight.Medium
                        Text(
                            labels[index],
                            Type.button.copy(fontWeight = weight, fontFeatureSettings = "tnum", textAlign = TextAlign.Center),
                            Modifier.padding(horizontal = 6.dp, vertical = 8.dp),
                            color = if (isChosen) colors.onChosen else colors.text,
                        )
                    }
                }
                if (rows.size > 1) repeat(3 - row.size) { Spacer(Modifier.weight(1f)) }
            }
        }
    }

/** A value that goes up and down in steps. A side that is null can go no further. */
@Composable
fun Stepper(value: String, colors: SheetColors, less: String, more: String, onLess: (() -> Unit)?, onMore: (() -> Unit)?) = Row(
    Modifier.fillMaxWidth().padding(bottom = 10.dp),
    Arrangement.SpaceBetween,
    Alignment.CenterVertically,
) {
    val tint = { on: Boolean -> if (on) colors.text else colors.text.copy(alpha = 0.3f) }
    IconButton(R.drawable.ic_minus, less, tint(onLess != null), { onLess?.invoke() })
    Text(value, Type.sheetTitle.copy(fontFeatureSettings = "tnum"), Modifier.semantics { liveRegion = LiveRegionMode.Polite }, colors.text)
    IconButton(R.drawable.ic_plus, more, tint(onMore != null), { onMore?.invoke() })
}

/** One thing to do, as a full-width row. */
@Composable
fun ActionRow(@DrawableRes icon: Int, label: String, note: String?, colors: SheetColors, onClick: () -> Unit) = Row(
    Modifier.fillMaxWidth().pressable(pressedScale = 0.98f, onClick = onClick).heightIn(min = 60.dp).padding(horizontal = 12.dp, vertical = 8.dp),
    Arrangement.spacedBy(16.dp),
    Alignment.CenterVertically,
) {
    Icon(icon, colors.text, 24.dp)
    Column {
        Text(label, Type.button, color = colors.text)
        if (note != null) Text(note, Type.small, color = colors.text.copy(alpha = 0.72f))
    }
}
