package io.github.hkvk.unabridged.states

import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.animateScrollBy
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.rememberLazyGridState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.input.rememberTextFieldState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.dp
import com.kyant.backdrop.backdrops.layerBackdrop
import com.kyant.backdrop.backdrops.rememberLayerBackdrop
import io.github.hkvk.unabridged.theme.BookColors
import io.github.hkvk.unabridged.theme.LocalPageColors
import io.github.hkvk.unabridged.theme.Type
import io.github.hkvk.unabridged.ui.dock.Dock
import io.github.hkvk.unabridged.ui.dock.DockMotion
import io.github.hkvk.unabridged.ui.dock.dockLayout
import io.github.hkvk.unabridged.ui.dock.fadeUnderDock
import io.github.hkvk.unabridged.ui.kit.LocalPlainSurfaces
import io.github.hkvk.unabridged.ui.kit.Text
import io.github.hkvk.unabridged.ui.kit.bookGlass
import io.github.hkvk.unabridged.ui.player.DOCKED_SOLID
import io.github.hkvk.unabridged.ui.player.placeAt

/** The dock over covers made to be hard to read against. */
val dockStates: Map<String, @Composable () -> Unit> = mapOf(
    "dock" to { DockOverCovers() },
    "dock-shrunk" to { DockOverCovers(shrunk = true) },
    "dock-moving" to { DockOverCovers(moving = true) },
    "dock-plain" to { CompositionLocalProvider(LocalPlainSurfaces provides true) { DockOverCovers() } },
)

private class HardCover(val ground: Color, val mark: Color)

private val covers = listOf(
    HardCover(Color.White, Color.Black),
    HardCover(Color.Black, Color.White),
    HardCover(Color(0xFFFFE600), Color(0xFF1A1A1A)),
    HardCover(Color(0xFFD0021B), Color.White),
    HardCover(Color(0xFF0B2A6F), Color(0xFFFFC400)),
    HardCover(Color(0xFF00C2A8), Color(0xFFFF2D78)),
)

@Composable
private fun DockOverCovers(shrunk: Boolean = false, moving: Boolean = false) = BoxWithConstraints(Modifier.fillMaxSize()) {
    val page = LocalPageColors.current.page
    val scope = rememberCoroutineScope()
    val motion = remember { DockMotion(scope).apply { setShrunk(shrunk) } }
    val layout = dockLayout(maxWidth.value, maxHeight.value, 24f)
    val behind = rememberLayerBackdrop {
        drawRect(page)
        drawContent()
    }
    val grid = rememberLazyGridState()
    LaunchedEffect(moving) { if (moving) grid.animateScrollBy(20_000f, tween(20_000, easing = LinearEasing)) }
    LazyVerticalGrid(
        GridCells.Fixed(3),
        Modifier.fillMaxSize().background(page).layerBackdrop(behind).fadeUnderDock(layout, page),
        grid,
        horizontalArrangement = Arrangement.spacedBy(10.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        items(90) { Cover(covers[(it * 5 + it / 3) % covers.size]) }
    }
    val dark = LocalPageColors.current.dark
    val book = remember(dark) { BookColors.from(Color(0xFF7A3B2E)).docked(dark) }
    val player = { layout.player(motion.shrunk) }
    val pill = RoundedCornerShape(30.dp)
    Box(Modifier.placeAt(player).bookGlass(behind, book.field, dark, pill))
    Column(
        Modifier.placeAt(player).clip(pill).background(book.field.copy(alpha = DOCKED_SOLID)).padding(start = 62.dp),
        Arrangement.Center,
    ) {
        Text("The Lantern Keepers", Type.miniTitle, color = book.text, maxLines = 1)
        Text("Chapter 4", Type.caption, color = book.text.copy(alpha = 0.76f), maxLines = 1)
    }
    Dock(motion, layout, rememberTextFieldState(), behind) {}
}

@Composable
private fun Cover(cover: HardCover) = Box(
    Modifier.aspectRatio(1f).background(cover.ground).drawBehind {
        repeat(5) { drawRect(cover.mark, Offset(size.width * it / 5, size.height * 0.62f), Size(size.width / 10, size.height * 0.38f)) }
    },
) { Text("THE BOLD\nTITLE", Type.section, Modifier.padding(8.dp), cover.mark) }
