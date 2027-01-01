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
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.toggleableState
import androidx.compose.ui.state.ToggleableState
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import io.github.hkvk.unabridged.R
import io.github.hkvk.unabridged.theme.LocalPageColors
import io.github.hkvk.unabridged.theme.Type
import io.github.hkvk.unabridged.ui.kit.ChoiceButton
import io.github.hkvk.unabridged.ui.kit.Icon
import io.github.hkvk.unabridged.ui.kit.IconButton
import io.github.hkvk.unabridged.ui.kit.Text
import io.github.hkvk.unabridged.ui.kit.pressable

/** Choices a few to a row, with the current one filled in. */
@Composable
fun Tiles(labels: List<String>, chosen: Int, colors: SheetColors, across: Int = 3, onChoose: (Int) -> Unit) =
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        val rows = labels.indices.chunked(across)
        rows.forEach { row ->
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                row.forEach { index ->
                    ChoiceButton(labels[index], index == chosen, Modifier.weight(1f), colors.forButtons()) { onChoose(index) }
                }
                if (rows.size > 1) repeat(across - row.size) { Spacer(Modifier.weight(1f)) }
            }
        }
    }

/** Compact pill chip for sheets: multi-select ([checkable] = true) or single-select ([checkable] = false). */
@Composable
fun CompactChip(
    label: String,
    chosen: Boolean,
    colors: SheetColors,
    checkable: Boolean,
    onClick: () -> Unit,
) {
    val haptics = LocalHapticFeedback.current
    val interaction = Modifier
        .pressable(role = if (checkable) Role.Checkbox else Role.RadioButton) {
            if (checkable) {
                haptics.performHapticFeedback(if (chosen) HapticFeedbackType.ToggleOff else HapticFeedbackType.ToggleOn)
            } else if (!chosen) {
                haptics.performHapticFeedback(HapticFeedbackType.SegmentTick)
            }
            onClick()
        }
        .semantics {
            if (checkable) toggleableState = ToggleableState(chosen) else selected = chosen
        }
    Row(
        interaction
            .heightIn(min = 38.dp)
            .background(if (chosen) colors.chosen else colors.fill, CircleShape)
            .padding(horizontal = 13.dp, vertical = 8.dp),
        Arrangement.spacedBy(6.dp),
        Alignment.CenterVertically,
    ) {
        if (checkable && chosen) {
            Icon(R.drawable.ic_tick, colors.onChosen, 14.dp)
        }
        Text(
            label,
            Type.small.copy(fontWeight = if (chosen) FontWeight.SemiBold else FontWeight.Medium),
            color = if (chosen) colors.onChosen else colors.text,
            maxLines = 1,
        )
    }
}

/** Compact two-option segmented pill (e.g. Grid | List) for a sheet title row. */
@Composable
fun SegmentedToggle(
    left: String,
    right: String,
    rightSelected: Boolean,
    colors: SheetColors,
    onSelect: (Boolean) -> Unit,
) {
    val haptics = LocalHapticFeedback.current
    Row(
        Modifier.background(colors.fill, CircleShape).padding(3.dp),
        horizontalArrangement = Arrangement.spacedBy(2.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        listOf(left to false, right to true).forEach { (label, isRight) ->
            val chosen = rightSelected == isRight
            Box(
                Modifier
                    .pressable(role = Role.RadioButton) {
                        if (!chosen) haptics.performHapticFeedback(HapticFeedbackType.SegmentTick)
                        onSelect(isRight)
                    }
                    .semantics { selected = chosen }
                    .heightIn(min = 32.dp)
                    .background(if (chosen) colors.chosen else Color.Transparent, CircleShape)
                    .padding(horizontal = 12.dp, vertical = 5.dp),
                Alignment.Center,
            ) {
                Text(
                    label,
                    Type.caption.copy(fontWeight = if (chosen) FontWeight.SemiBold else FontWeight.Medium),
                    color = if (chosen) colors.onChosen else colors.text.copy(alpha = 0.76f),
                    maxLines = 1,
                )
            }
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

/** Names the choices under it. */
@Composable
fun GroupName(name: String, colors: SheetColors) =
    Text(name, Type.small, Modifier.padding(start = 12.dp, top = 14.dp, bottom = 8.dp).semantics { heading() }, colors.text.copy(alpha = 0.76f))

/** Like [GroupName], with an optional trailing action (e.g. "Clear"). */
@Composable
fun GroupHeader(name: String, colors: SheetColors, actionLabel: String? = null, onAction: (() -> Unit)? = null) = Row(
    Modifier.fillMaxWidth().padding(start = 12.dp, end = 8.dp, top = 8.dp, bottom = 6.dp),
    Arrangement.SpaceBetween,
    Alignment.CenterVertically,
) {
    Text(name, Type.small, Modifier.semantics { heading() }, colors.text.copy(alpha = 0.76f))
    if (actionLabel != null && onAction != null) {
        Box(
            Modifier.pressable(onClick = onAction).heightIn(min = 32.dp).padding(horizontal = 6.dp),
            Alignment.Center,
        ) {
            Text(actionLabel, Type.small.copy(fontWeight = FontWeight.SemiBold), color = LocalPageColors.current.accent)
        }
    }
}
