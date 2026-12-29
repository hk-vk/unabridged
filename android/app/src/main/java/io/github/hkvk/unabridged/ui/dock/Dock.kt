package io.github.hkvk.unabridged.ui.dock

import androidx.annotation.DrawableRes
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.requiredWidth
import androidx.compose.foundation.layout.wrapContentWidth
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.input.TextFieldLineLimits
import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.compositeOver
import androidx.compose.ui.graphics.drawscope.scale
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.unit.dp
import com.kyant.backdrop.Backdrop
import io.github.hkvk.unabridged.R
import io.github.hkvk.unabridged.theme.LocalPageColors
import io.github.hkvk.unabridged.theme.PageColors
import io.github.hkvk.unabridged.theme.Type
import io.github.hkvk.unabridged.ui.kit.Icon
import io.github.hkvk.unabridged.ui.kit.IconButton
import io.github.hkvk.unabridged.ui.kit.Text
import io.github.hkvk.unabridged.ui.kit.glass
import io.github.hkvk.unabridged.ui.player.placeAt
import kotlin.math.abs
import kotlin.math.roundToInt

private class TabLook(val name: String, @param:DrawableRes val icon: Int, @param:DrawableRes val chosenIcon: Int)

private val looks = mapOf(
    Tab.Home to TabLook("Home", R.drawable.ic_home, R.drawable.ic_home_selected),
    Tab.Library to TabLook("Library", R.drawable.ic_library, R.drawable.ic_library_selected),
    Tab.Explore to TabLook("Explore", R.drawable.ic_explore, R.drawable.ic_explore_selected),
)

/** Three names have to fit side by side on the narrowest phone, however large its text is. */
private val LARGEST_NAME = 17.dp

/** The floating tab bar and search, which share the bottom edge and trade width. */
@Composable
fun Dock(
    motion: DockMotion,
    layout: DockLayout,
    query: TextFieldState,
    behind: Backdrop,
    showExplore: Boolean = true,
    onSameTab: () -> Unit,
) {
    val colors = LocalPageColors.current
    val shape = RoundedCornerShape((DOCK_HEIGHT / 2).dp)
    val bar = { Rect(layout.left, layout.barTop, layout.left + layout.barWidth(motion.small), layout.barTop + DOCK_HEIGHT) }
    val search = {
        val right = layout.left + layout.width
        Rect(right - layout.searchWidth(motion.searchOpen), layout.barTop, right, layout.barTop + DOCK_HEIGHT)
    }
    Box(Modifier.placeAt(bar).glass(behind, colors, shape).clip(shape)) { Tabs(motion, layout, showExplore, onSameTab) }
    Box(Modifier.placeAt(search).glass(behind, colors, shape).clip(shape)) { SearchField(motion, query) }
}

/** Nearly solid, so the chosen tab stands out whatever is behind the glass. */
fun chosenPill(colors: PageColors): Color = colors.accent.copy(alpha = 0.14f).compositeOver(colors.page).copy(alpha = 0.8f)

@Composable
private fun Tabs(motion: DockMotion, layout: DockLayout, showExplore: Boolean, onSameTab: () -> Unit) {
    val haptics = LocalHapticFeedback.current
    val colors = LocalPageColors.current
    val visibleTabs = remember(showExplore) { if (showExplore) Tab.entries else listOf(Tab.Home, Tab.Library) }
    val tabWidth = layout.tabWidth(visibleTabs.size)
    val pillColor = chosenPill(colors)
    val choose by rememberUpdatedState { tab: Tab ->
        if (tab == motion.tab && !motion.searching) onSameTab() else haptics.performHapticFeedback(HapticFeedbackType.SegmentTick)
        motion.choose(tab)
    }
    Row(
        Modifier
            .fillMaxSize()
            .pointerInput(tabWidth, visibleTabs) {
                fun tabAt(x: Float) = ((x / density - DockLayout.TAB_INSET) / tabWidth - 0.5f).coerceIn(0f, visibleTabs.size - 1f)
                awaitEachGesture {
                    val down = awaitFirstDown()
                    val small = motion.small > 0.5f
                    if (!small) {
                        motion.lift(true)
                        motion.moveBubble(tabAt(down.position.x).roundToInt().toFloat())
                    }
                    var at = down.position.x
                    var sliding = false
                    var pressed = true
                    while (pressed) {
                        val change = awaitPointerEvent().changes.find { it.id == down.id } ?: break
                        change.consume()
                        at = change.position.x
                        pressed = change.pressed
                        if (abs(at - down.position.x) > 6.dp.toPx()) sliding = true
                        if (sliding && !small && pressed) motion.moveBubble(tabAt(at))
                    }
                    motion.lift(false)
                    when {
                        !small -> choose(visibleTabs[tabAt(at).roundToInt().coerceIn(0, visibleTabs.lastIndex)])
                        motion.searching -> choose(motion.tab)
                        else -> motion.setShrunk(false)
                    }
                }
            }
            .wrapContentWidth(Alignment.Start, unbounded = true)
            .graphicsLayer { translationX = motion.small * (DOCK_HEIGHT / 2 - DockLayout.TAB_INSET - tabWidth * (motion.tab.ordinal + 0.5f)) * density }
            .padding(DockLayout.TAB_INSET.dp)
            .drawBehind {
                // The bubble grows when a finger picks it up, and stretches with its speed.
                val visible = (1 - motion.small * 3).coerceAtLeast(0f)
                val stretch = (abs(motion.bubbleSpeed) * 0.028f).coerceAtMost(0.22f)
                val grown = 1 + motion.lifted * 0.06f
                val pill = Size(tabWidth * density, size.height)
                translate(motion.bubbleAt * pill.width) {
                    scale(grown + stretch, grown - stretch * 0.6f, pivot = Offset(pill.width / 2, pill.height / 2)) {
                        drawRoundRect(pillColor, size = pill, cornerRadius = CornerRadius(pill.height / 2), alpha = (1 - motion.lifted * 0.25f) * visible)
                    }
                }
            },
    ) {
        visibleTabs.forEach { tab -> TabItem(tab, tab == motion.tab, tabWidth, motion) { choose(tab) } }
    }
}

@Composable
private fun TabItem(tab: Tab, chosen: Boolean, tabWidth: Float, motion: DockMotion, onChoose: () -> Unit) {
    val colors = LocalPageColors.current
    val look = looks.getValue(tab)
    val tint = if (chosen) colors.accent else colors.ink
    Column(
        Modifier
            .requiredWidth(tabWidth.dp)
            .height(52.dp)
            .graphicsLayer { if (!chosen) alpha = (1 - motion.small * 3).coerceAtLeast(0f) }
            .semantics(mergeDescendants = true) {
                role = Role.Tab
                selected = chosen
                contentDescription = look.name
                onClick { onChoose(); true }
            },
        Arrangement.Center,
        Alignment.CenterHorizontally,
    ) {
        Icon(
            if (chosen) look.chosenIcon else look.icon,
            tint,
            22.dp,
            Modifier.graphicsLayer { translationY = motion.small * 8 * density },
        )
        Text(
            look.name,
            Type.tab.copy(
                fontWeight = if (chosen) FontWeight.SemiBold else FontWeight.Medium,
                fontSize = with(LocalDensity.current) { minOf(Type.tab.fontSize.toDp(), LARGEST_NAME).toSp() },
            ),
            Modifier.padding(top = 1.dp).graphicsLayer { alpha = (1 - motion.small * 3).coerceAtLeast(0f) },
            tint,
            maxLines = 1,
        )
    }
}

@Composable
private fun SearchField(motion: DockMotion, query: TextFieldState) {
    val colors = LocalPageColors.current
    val focus = remember { FocusRequester() }
    val keyboard = LocalSoftwareKeyboardController.current
    val showsField by remember { derivedStateOf { motion.searching || motion.searchOpen > 0.1f } }
    Row(Modifier.fillMaxSize(), verticalAlignment = Alignment.CenterVertically) {
        IconButton(R.drawable.ic_search, "Search", colors.ink, { motion.openSearch() }, size = 60.dp, iconSize = 22.dp)
        if (showsField) {
            BasicTextField(
                query,
                Modifier.fillMaxWidth().offset(x = (-6).dp).padding(end = 10.dp).focusRequester(focus)
                    .graphicsLayer { alpha = (motion.searchOpen * 3 - 2).coerceAtLeast(0f) }
                    .semantics { contentDescription = "Search books" },
                textStyle = Type.button.copy(color = colors.ink),
                keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
                onKeyboardAction = { keyboard?.hide() },
                lineLimits = TextFieldLineLimits.SingleLine,
                cursorBrush = SolidColor(colors.accent),
                decorator = { field ->
                    if (query.text.isEmpty()) Text("Title or author", Type.button, color = colors.ink.copy(alpha = 0.8f), maxLines = 1)
                    field()
                },
            )
            LaunchedEffect(motion.searching) { if (motion.searching && motion.typing) focus.requestFocus() }
        }
    }
}
