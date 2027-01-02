package io.github.hkvk.unabridged.ui

import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.disabled
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.kyant.backdrop.Backdrop
import io.github.hkvk.unabridged.R
import io.github.hkvk.unabridged.UnabridgedApp
import io.github.hkvk.unabridged.book.Filter
import io.github.hkvk.unabridged.book.Listing
import io.github.hkvk.unabridged.book.Picked
import io.github.hkvk.unabridged.theme.LocalPageColors
import io.github.hkvk.unabridged.theme.Type
import io.github.hkvk.unabridged.ui.dock.DOCK_HEIGHT
import io.github.hkvk.unabridged.ui.dock.DockLayout
import io.github.hkvk.unabridged.ui.kit.Icon
import io.github.hkvk.unabridged.ui.kit.IconButton
import io.github.hkvk.unabridged.ui.kit.SoftOut
import io.github.hkvk.unabridged.ui.kit.Text
import io.github.hkvk.unabridged.ui.kit.glass
import io.github.hkvk.unabridged.ui.kit.glassBar
import io.github.hkvk.unabridged.ui.kit.pressable
import io.github.hkvk.unabridged.ui.player.placeAt

/** Picking several books in the library, to do one thing with all of them. */
@Stable
class Selecting {
    /** The ids of the picked books. Null while books open as usual. */
    private var picked by mutableStateOf<Set<String>?>(null)

    val on: Boolean get() = picked != null

    fun has(id: String): Boolean = picked?.contains(id) == true

    fun start(id: String) {
        picked = setOf(id)
    }

    fun toggle(id: String) {
        picked = picked?.let { if (id in it) it - id else it + id }
    }

    fun choose(books: List<Listing>) {
        picked = books.mapTo(HashSet()) { it.id }
    }

    fun stop() {
        picked = null
    }
}

private val BAR = 44.dp

/** In place of the library's header while selecting. It stays as the page scrolls. */
@Composable
fun SelectingHeader(selecting: Selecting, shown: List<Listing>, glassBehind: Backdrop, modifier: Modifier = Modifier) {
    val colors = LocalPageColors.current
    val label = Type.small.copy(fontWeight = FontWeight.Medium)
    val count = shown.count { selecting.has(it.id) }
    val all = shown.isNotEmpty() && count == shown.size
    Row(modifier.padding(horizontal = 16.dp).fillMaxWidth(), Arrangement.SpaceBetween, Alignment.CenterVertically) {
        Row(Modifier.glassBar(glassBehind, colors).padding(end = 16.dp), verticalAlignment = Alignment.CenterVertically) {
            IconButton(R.drawable.ic_cancel, "Stop selecting", colors.ink, selecting::stop, size = BAR, iconSize = 17.dp)
            Text(
                if (count == 0) "Select books" else "$count selected",
                label,
                Modifier.semantics { liveRegion = LiveRegionMode.Polite },
                colors.ink,
                maxLines = 1,
            )
        }
        Box(
            Modifier.glassBar(glassBehind, colors).pressable { selecting.choose(if (all) emptyList() else shown) }
                .height(BAR).padding(horizontal = 16.dp),
            Alignment.Center,
        ) { Text(if (all) "Clear" else "Select all", label, color = colors.ink, maxLines = 1) }
    }
}

/** What to do with the picked books, where the dock was. */
@Composable
fun SelectionBar(app: UnabridgedApp, stage: Stage, layout: DockLayout, behind: Backdrop, actions: BookActions) {
    val selecting = stage.selecting
    val atLibrary = stage.atLibrary
    LaunchedEffect(atLibrary) { if (!atLibrary) selecting.stop() }
    val up by animateFloatAsState(if (selecting.on) 1f else 0f, tween(240, easing = SoftOut), label = "selection bar")
    if (up == 0f) return
    val shelf by app.shelf.collectAsStateWithLifecycle()
    val source by app.settings.sourceFilter.collectAsStateWithLifecycle()
    val view by app.settings.libraryView.collectAsStateWithLifecycle()
    val shown = remember(shelf, source, view) { shelf?.fromSource(source)?.let { view.of(view.from(it)) }.orEmpty() }
    val picked = Picked(shown.filter { selecting.has(it.id) })
    val hidden = Filter.Hidden in view.filters
    val shape = RoundedCornerShape(26.dp)
    val at = { Rect(layout.left, layout.barTop, layout.left + layout.width, layout.barTop + DOCK_HEIGHT) }
    Box(
        Modifier
            .graphicsLayer {
                alpha = up
                translationY = (1 - up) * DOCK_HEIGHT * density
            }
            .placeAt(at),
        Alignment.Center,
    ) {
        Row(
            Modifier.glass(behind, LocalPageColors.current, shape).clip(shape).pointerInput(Unit) { detectTapGestures {} }
                .height(52.dp).padding(horizontal = 8.dp),
        ) {
            val any = picked.books.isNotEmpty()
            if (hidden) Act(R.drawable.ic_reset, "Show again", any) { actions.showAgain(picked.books) }
            if (picked.removes) Act(R.drawable.ic_delete, "Remove", true, "Remove downloads") { actions.askToRemoveDownloads(picked.downloaded) }
            else Act(R.drawable.ic_download, "Download", picked.toDownload.isNotEmpty()) { actions.download(picked.toDownload) }
            if (picked.unfinishes) Act(R.drawable.ic_reset, "Unfinished", true, "Mark as unfinished") { actions.markFinished(picked.finished, false) }
            else Act(R.drawable.ic_finished, "Finished", picked.unfinished.isNotEmpty(), "Mark as finished") { actions.markFinished(picked.unfinished, true) }
            if (!hidden) Act(R.drawable.ic_cancel, "Hide", any) { actions.hide(picked.books) }
        }
    }
}

/** [says] is what a screen reader hears when there is room for less. */
@Composable
private fun Act(icon: Int, label: String, works: Boolean, says: String = label, onClick: () -> Unit) {
    val colors = LocalPageColors.current
    val press = if (works) Modifier.pressable(says, onClick = onClick) else Modifier.alpha(0.38f).semantics(mergeDescendants = true) {
        role = Role.Button
        contentDescription = says
        disabled()
    }
    Row(press.fillMaxHeight().padding(horizontal = 12.dp), Arrangement.spacedBy(6.dp), Alignment.CenterVertically) {
        Icon(icon, colors.ink, 18.dp)
        // Three of them have to fit side by side however large the text is.
        val size = with(LocalDensity.current) { minOf(Type.small.fontSize.toDp(), 15.dp).toSp() }
        Text(label, Type.small.copy(fontSize = size, fontWeight = FontWeight.Medium), Modifier.clearAndSetSemantics {}, colors.ink, maxLines = 1)
    }
}
