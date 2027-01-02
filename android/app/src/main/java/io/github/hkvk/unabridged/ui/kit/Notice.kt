package io.github.hkvk.unabridged.ui.kit

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import io.github.hkvk.unabridged.theme.LocalPageColors
import io.github.hkvk.unabridged.theme.Type

/** Something to do about a notice, at its end. */
class NoticeAction(val label: String, val onClick: () -> Unit)

/** A short message above the dock, with an [icon] before it and an [action] after it if there are any. Null takes it away. */
@Composable
fun Notice(text: String?, modifier: Modifier = Modifier, icon: (@Composable () -> Unit)? = null, action: NoticeAction? = null) {
    val colors = LocalPageColors.current
    // What it says stays while the notice fades out.
    var last by remember { mutableStateOf("") }
    var lastIcon by remember { mutableStateOf<(@Composable () -> Unit)?>(null) }
    var lastAction by remember { mutableStateOf<NoticeAction?>(null) }
    if (text != null) {
        last = text
        lastIcon = icon
        lastAction = action
    }
    AnimatedVisibility(
        text != null,
        modifier,
        fadeIn(tween(200)) + slideInVertically(tween(280, easing = SoftOut)) { it / 3 },
        fadeOut(tween(160)) + slideOutVertically(tween(160)) { it / 3 },
    ) {
        val shape = RoundedCornerShape(20.dp)
        Row(
            Modifier.padding(horizontal = 12.dp).widthIn(max = 480.dp).shadow(10.dp, shape).background(colors.solid, shape)
                .padding(horizontal = 18.dp, vertical = 12.dp).semantics(mergeDescendants = true) { liveRegion = LiveRegionMode.Polite },
            Arrangement.spacedBy(10.dp),
            Alignment.CenterVertically,
        ) {
            lastIcon?.invoke()
            Text(last, Type.body, Modifier.weight(1f, fill = false), colors.onSolid)
            lastAction?.let { TextButton(it.label, Modifier.padding(start = 8.dp), colors.onSolid, onClick = it.onClick) }
        }
    }
}
