package io.github.hkvk.unabridged.ui.settings

import androidx.annotation.DrawableRes
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.toggleableState
import androidx.compose.ui.state.ToggleableState
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import io.github.hkvk.unabridged.R
import io.github.hkvk.unabridged.theme.LocalPageColors
import io.github.hkvk.unabridged.theme.Type
import io.github.hkvk.unabridged.ui.kit.Icon
import io.github.hkvk.unabridged.ui.kit.SoftOut
import io.github.hkvk.unabridged.ui.kit.Text
import io.github.hkvk.unabridged.ui.kit.lerp
import io.github.hkvk.unabridged.ui.kit.pressable

/** Rows that belong together, on one ground with a line between them, which starts under their labels at [lineStart]. */
@Composable
fun SettingsGroup(title: String?, rows: List<@Composable () -> Unit>, lineStart: Dp = 52.dp) {
    val colors = LocalPageColors.current
    Column {
        if (title != null) {
            Text(
                title, Type.small.copy(fontWeight = FontWeight.SemiBold),
                Modifier.padding(start = 32.dp, end = 32.dp, top = 26.dp, bottom = 8.dp).semantics { heading() }, colors.soft,
            )
        }
        Column(Modifier.padding(horizontal = 16.dp).fillMaxWidth().clip(RoundedCornerShape(24.dp)).background(colors.fill)) {
            rows.forEachIndexed { index, row ->
                if (index > 0) Box(Modifier.padding(start = lineStart).fillMaxWidth().height(1.dp).background(colors.hairline))
                row()
            }
        }
    }
}

/** A row that leads somewhere. [value] is what is chosen there now. */
@Composable
fun SettingsRow(@DrawableRes icon: Int, label: String, value: String? = null, note: String? = null, onClick: () -> Unit) =
    RowFrame(icon, label, note, value, Modifier.pressable(pressedScale = 0.98f, onClick = onClick)) {
        Icon(R.drawable.ic_chevron_down, LocalPageColors.current.soft, 16.dp, Modifier.rotate(-90f))
    }

/** A row that is on or off. */
@Composable
fun SwitchRow(@DrawableRes icon: Int, label: String, on: Boolean, note: String? = null, onClick: () -> Unit) {
    RowFrame(icon, label, note, null, Modifier.toggles(on, onClick)) { Switch(on) }
}

/** Makes something a switch that [onClick] turns. */
@Composable
fun Modifier.toggles(on: Boolean, onClick: () -> Unit): Modifier {
    val haptics = LocalHapticFeedback.current
    return pressable(role = Role.Switch, pressedScale = 0.98f) {
        haptics.performHapticFeedback(if (on) HapticFeedbackType.ToggleOff else HapticFeedbackType.ToggleOn)
        onClick()
    }.semantics { toggleableState = ToggleableState(on) }
}

/** [value] moves under the label when large text leaves no room beside it. Without a [tint], [icon] keeps its own colors. */
@Composable
fun RowFrame(
    @DrawableRes icon: Int,
    label: String,
    note: String?,
    value: String?,
    modifier: Modifier = Modifier,
    tint: Color? = LocalPageColors.current.accent,
    end: @Composable () -> Unit,
) = Row(
    modifier.fillMaxWidth().heightIn(min = 56.dp).padding(start = 16.dp, end = 14.dp, top = 9.dp, bottom = 9.dp),
    Arrangement.spacedBy(14.dp),
    Alignment.CenterVertically,
) {
    val colors = LocalPageColors.current
    Icon(icon, tint, 22.dp)
    FlowRow(Modifier.weight(1f), Arrangement.SpaceBetween, itemVerticalAlignment = Alignment.CenterVertically) {
        Column(Modifier.padding(end = 10.dp)) {
            Text(label, Type.button)
            if (note != null) Text(note, Type.caption, color = colors.soft)
        }
        if (value != null) Text(value, Type.body, color = colors.soft)
    }
    end()
}

@Composable
fun Switch(on: Boolean, modifier: Modifier = Modifier) {
    val colors = LocalPageColors.current
    val at by animateFloatAsState(if (on) 1f else 0f, tween(200, easing = SoftOut), label = "switch")
    Canvas(modifier.size(50.dp, 30.dp)) {
        drawRoundRect(lerp(colors.ink.copy(alpha = 0.26f), colors.accent, at), cornerRadius = CornerRadius(size.height / 2))
        drawCircle(Color.White, 12.dp.toPx(), Offset(lerp(15f, 35f, at) * density, size.height / 2))
    }
}
