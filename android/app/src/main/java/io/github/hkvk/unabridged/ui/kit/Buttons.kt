package io.github.hkvk.unabridged.ui.kit

import androidx.annotation.DrawableRes
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.disabled
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import io.github.hkvk.unabridged.theme.BookColors
import io.github.hkvk.unabridged.theme.LocalPageColors
import io.github.hkvk.unabridged.theme.PageColors
import io.github.hkvk.unabridged.theme.Type

/** How tall every button with a background is, on pages, in sheets and over a book's colours. */
val BUTTON_HEIGHT = 52.dp

/** What buttons are painted with. Pages, sheets and the player each have their own. */
class ButtonColors(val solid: Color, val onSolid: Color, val fill: Color, val onFill: Color)

fun PageColors.forButtons() = ButtonColors(solid, onSolid, fill, ink)

fun BookColors.forButtons() = ButtonColors(light, deep, Color.White.copy(alpha = 0.1f), onField)

/** The shape of every button with a background. */
fun Modifier.pill(color: Color) = background(color, CircleShape).heightIn(min = BUTTON_HEIGHT)

/** The main thing to do. A place has one at most. */
@Composable
fun SolidButton(
    label: String,
    modifier: Modifier = Modifier.fillMaxWidth(),
    colors: ButtonColors = LocalPageColors.current.forButtons(),
    @DrawableRes icon: Int? = null,
    onClick: () -> Unit,
) = Labelled(label, icon, colors.onSolid, modifier.pressable(onClick = onClick).pill(colors.solid))

/** Anything else to do there. */
@Composable
fun QuietButton(
    label: String,
    modifier: Modifier = Modifier.fillMaxWidth(),
    colors: ButtonColors = LocalPageColors.current.forButtons(),
    onClick: () -> Unit,
) = Labelled(label, null, colors.onFill, modifier.pressable(onClick = onClick).pill(colors.fill))

@Composable
private fun Labelled(label: String, @DrawableRes icon: Int?, color: Color, modifier: Modifier) = Row(
    modifier.padding(horizontal = 20.dp, vertical = 8.dp),
    Arrangement.spacedBy(9.dp, Alignment.CenterHorizontally),
    Alignment.CenterVertically,
) {
    if (icon != null) Icon(icon, color, 20.dp)
    Text(label, Type.button.copy(textAlign = TextAlign.Center), color = color)
}

/** One of a few choices side by side. The chosen one is filled in. */
@Composable
fun ChoiceButton(
    label: String,
    chosen: Boolean,
    modifier: Modifier = Modifier,
    colors: ButtonColors = LocalPageColors.current.forButtons(),
    /** The room beside the label. A button that isn't given a width needs more. */
    side: Dp = 8.dp,
    onClick: () -> Unit,
) {
    val haptics = LocalHapticFeedback.current
    Box(
        modifier.pressable(role = Role.RadioButton) {
            if (!chosen) haptics.performHapticFeedback(HapticFeedbackType.SegmentTick)
            onClick()
        }.semantics { selected = chosen }.pill(if (chosen) colors.solid else colors.fill),
        Alignment.Center,
    ) {
        Text(
            label,
            Type.button.copy(fontFeatureSettings = "tnum", textAlign = TextAlign.Center),
            Modifier.padding(horizontal = side, vertical = 8.dp),
            if (chosen) colors.onSolid else colors.onFill,
        )
    }
}

/** Makes text smaller or larger, and shows which by the size of its letter. */
@Composable
fun LetterButton(
    label: String,
    size: Float,
    enabled: Boolean,
    modifier: Modifier = Modifier,
    colors: ButtonColors = LocalPageColors.current.forButtons(),
    onClick: () -> Unit,
) = Box(
    modifier
        .then(
            if (enabled) Modifier.pressable(label, onClick = onClick)
            else Modifier.semantics(mergeDescendants = true) {
                contentDescription = label
                role = Role.Button
                disabled()
            },
        )
        .graphicsLayer { alpha = if (enabled) 1f else 0.4f }
        .widthIn(min = BUTTON_HEIGHT).pill(colors.fill),
    Alignment.Center,
) {
    Text(
        "A",
        Type.section.copy(fontSize = (size / LocalDensity.current.fontScale).sp),
        Modifier.clearAndSetSemantics {},
        color = colors.onFill,
    )
}

/** Something small to do, beside or under what it is about. [says] is for a screen reader when the label alone isn't clear. */
@Composable
fun TextButton(
    label: String,
    modifier: Modifier = Modifier,
    color: Color = LocalPageColors.current.accent,
    says: String? = null,
    onClick: () -> Unit,
) = Box(modifier.pressable(says, onClick = onClick).heightIn(min = 48.dp), Alignment.CenterStart) {
    Text(label, Type.button, if (says != null) Modifier.clearAndSetSemantics {} else Modifier, color = color)
}
