package io.github.hkvk.unabridged.ui.player

import androidx.annotation.DrawableRes
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import io.github.hkvk.unabridged.R
import io.github.hkvk.unabridged.playback.Playback
import io.github.hkvk.unabridged.playback.SKIP_MS
import io.github.hkvk.unabridged.theme.BookColors
import io.github.hkvk.unabridged.theme.Type
import io.github.hkvk.unabridged.ui.kit.Icon
import io.github.hkvk.unabridged.ui.kit.IconButton
import io.github.hkvk.unabridged.ui.kit.SoftOut
import io.github.hkvk.unabridged.ui.kit.Text
import io.github.hkvk.unabridged.ui.kit.pressable

@Composable
fun PlayerControls(playing: Boolean, loading: Boolean, playback: Playback, colors: BookColors, modifier: Modifier = Modifier) {
    val quiet = colors.onField.copy(alpha = 0.72f)
    Row(modifier.height(84.dp), Arrangement.SpaceBetween, Alignment.CenterVertically) {
        IconButton(R.drawable.ic_previous, "Previous chapter", quiet, playback::previousChapter, size = 56.dp, iconSize = 21.dp)
        SkipButton(R.drawable.ic_back_30, "Back 30 seconds", colors.onField, turn = -22f) { playback.skip(-SKIP_MS) }
        PlayButton(playing, colors, playback::toggle, buttonSize = 78, iconSize = 36, loading = loading)
        SkipButton(R.drawable.ic_forward_30, "Forward 30 seconds", colors.onField, turn = 22f) { playback.skip(SKIP_MS) }
        IconButton(R.drawable.ic_next, "Next chapter", quiet, playback::nextChapter, size = 56.dp, iconSize = 21.dp)
    }
}

/** The one solid button, in the book's light colour. */
@Composable
fun PlayButton(
    playing: Boolean,
    colors: BookColors,
    onClick: () -> Unit,
    buttonSize: Int,
    iconSize: Int,
    modifier: Modifier = Modifier,
    label: String = if (playing) "Pause" else "Play",
    loading: Boolean = false,
) = Box(
    modifier.pressable(label, onClick = onClick).size(buttonSize.dp).background(colors.light, CircleShape),
    Alignment.Center,
) { PlayPauseIcon(playing, loading, colors.deep, iconSize.dp) }

/** Turns a little the way it skips while pressed. */
@Composable
private fun SkipButton(@DrawableRes icon: Int, label: String, tint: Color, turn: Float, onClick: () -> Unit) {
    val touch = remember { MutableInteractionSource() }
    val pressed by touch.collectIsPressedAsState()
    val angle by animateFloatAsState(if (pressed) turn else 0f, tween(350, easing = SoftOut), label = "skip")
    Box(
        Modifier.size(56.dp).clickable(touch, null, role = Role.Button, onClick = onClick)
            .semantics { contentDescription = label },
        Alignment.Center,
    ) { Icon(icon, tint, 31.dp, Modifier.graphicsLayer { rotationZ = angle }) }
}

@Composable
fun PlayerTools(
    speed: String,
    sleep: String,
    color: Color,
    onSpeed: () -> Unit,
    onSleep: () -> Unit,
    onChapters: () -> Unit,
    /** Null where there is no room for the words. */
    onReadAlong: (() -> Unit)?,
    modifier: Modifier = Modifier,
) = Row(modifier.fillMaxWidth().height(48.dp), Arrangement.SpaceBetween) {
    // Large text leaves room for the icons only.
    val named = LocalDensity.current.fontScale <= 1.3f
    Tool(speed, null, color, Alignment.CenterStart, "Speed, $speed", onSpeed)
    Tool(sleep, R.drawable.ic_moon, color, Alignment.Center, if (sleep == "Sleep") "Sleep timer" else "Sleep timer, $sleep", onSleep)
    Tool("Chapters".takeIf { named }, R.drawable.ic_chapters, color, if (onReadAlong == null) Alignment.CenterEnd else Alignment.Center, "Chapters", onChapters)
    if (onReadAlong != null) Tool("Read".takeIf { named }, R.drawable.ic_read_along, color, Alignment.CenterEnd, "Read along", onReadAlong)
}

@Composable
private fun Tool(
    text: String?,
    @DrawableRes icon: Int?,
    color: Color,
    align: Alignment,
    label: String,
    onClick: () -> Unit,
) = Box(Modifier.pressable(label, onClick = onClick).height(48.dp).widthIn(min = 48.dp), align) {
    Row(horizontalArrangement = Arrangement.spacedBy(7.dp), verticalAlignment = Alignment.CenterVertically) {
        val tint = color.copy(alpha = 0.86f)
        if (icon != null) Icon(icon, tint, 18.dp)
        if (text != null) Text(text, Type.tool, color = tint, maxLines = 1)
    }
}
