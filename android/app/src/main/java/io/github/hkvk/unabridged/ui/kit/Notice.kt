package io.github.hkvk.unabridged.ui.kit

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import io.github.hkvk.unabridged.theme.LocalPageColors
import io.github.hkvk.unabridged.theme.Type

/** A short message above the dock. Null takes it away. */
@Composable
fun Notice(text: String?, modifier: Modifier = Modifier) {
    val colors = LocalPageColors.current
    // The words stay while the notice fades out.
    var last by remember { mutableStateOf("") }
    if (text != null) last = text
    AnimatedVisibility(
        text != null,
        modifier,
        fadeIn(tween(200)) + slideInVertically(tween(280, easing = SoftOut)) { it / 3 },
        fadeOut(tween(160)) + slideOutVertically(tween(160)) { it / 3 },
    ) {
        val shape = RoundedCornerShape(20.dp)
        Text(
            last,
            Type.body,
            Modifier.padding(horizontal = 12.dp).widthIn(max = 480.dp).shadow(10.dp, shape).background(colors.solid, shape)
                .padding(horizontal = 18.dp, vertical = 12.dp).semantics { liveRegion = LiveRegionMode.Polite },
            colors.onSolid,
        )
    }
}
