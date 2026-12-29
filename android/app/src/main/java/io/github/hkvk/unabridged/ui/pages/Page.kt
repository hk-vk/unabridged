package io.github.hkvk.unabridged.ui.pages

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithCache
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Paint
import androidx.compose.ui.graphics.drawscope.clipRect
import androidx.compose.ui.graphics.withSaveLayer
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.kyant.backdrop.Backdrop
import io.github.hkvk.unabridged.R
import io.github.hkvk.unabridged.app
import io.github.hkvk.unabridged.book.BookSource
import io.github.hkvk.unabridged.hasUpdateBadge
import io.github.hkvk.unabridged.theme.LocalPageColors
import io.github.hkvk.unabridged.theme.Type
import io.github.hkvk.unabridged.ui.kit.Icon
import io.github.hkvk.unabridged.ui.kit.IconButton
import io.github.hkvk.unabridged.ui.kit.Text
import io.github.hkvk.unabridged.ui.kit.glassBar
import io.github.hkvk.unabridged.ui.loading.WorkingArc
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged

/** What every page needs to place itself between the status bar and the dock. In dp. */
data class PageEdges(val top: Float, val bottom: Float)

/** The first row of a page: its name, and the account button at the end. */
@Composable
fun PageHeader(
    title: String,
    glassBehind: Backdrop,
    onAccount: () -> Unit,
    onAdd: (() -> Unit)? = null,
    onView: (() -> Unit)? = null,
    /** Some books are left out, which the view button's colour gives away. */
    filtered: Boolean = false,
    /** Shows that newer books are being looked for while the known ones stay. */
    refreshing: Boolean = false,
    /** Shown under the title when a single library source is selected. */
    subtitle: String? = null,
) = Row(
    Modifier.fillMaxWidth().padding(start = 20.dp, end = 16.dp, bottom = 12.dp).heightIn(min = 46.dp),
    Arrangement.spacedBy(8.dp),
    Alignment.CenterVertically,
) {
    val colors = LocalPageColors.current
    Column(Modifier.weight(1f)) {
        Text(title, Type.page, Modifier.semantics { heading() }, maxLines = 1)
        if (!subtitle.isNullOrBlank()) {
            Text(subtitle, Type.caption, color = colors.soft, maxLines = 1)
        }
    }
    AnimatedVisibility(refreshing, enter = fadeIn(tween(200)), exit = fadeOut(tween(200))) {
        WorkingArc(colors.soft, Modifier.padding(end = 6.dp).semantics { contentDescription = "Looking for new books" })
    }
    if (onView != null || onAdd != null) {
        Row(Modifier.glassBar(glassBehind, colors).padding(horizontal = 2.dp), verticalAlignment = Alignment.CenterVertically) {
            if (onView != null) {
                IconButton(R.drawable.ic_sort, "Sort and filter", if (filtered) colors.accent else colors.ink, onView, size = 44.dp, iconSize = 21.dp)
            }
            if (onAdd != null) {
                IconButton(R.drawable.ic_plus, "Add books", colors.ink, onAdd, size = 44.dp, iconSize = 21.dp)
            }
        }
    }
    val app = LocalContext.current.app
    val hasUpdateFlow = remember(app) {
        combine(app.updates.state, app.updates.dismissedVersion, ::hasUpdateBadge).distinctUntilChanged()
    }
    val hasUpdate by hasUpdateFlow.collectAsStateWithLifecycle(initialValue = false)
    val sourceFilter by app.settings.sourceFilter.collectAsStateWithLifecycle()
    val switcherIcon = when (sourceFilter) {
        BookSource.Audiobookshelf -> R.drawable.ic_audiobookshelf
        BookSource.Local -> R.drawable.ic_folder
        BookSource.Audible -> R.drawable.ic_headphones
        null -> R.drawable.ic_account
    }
    Box {
        Row(
            Modifier
                .glassBar(glassBehind, colors)
                .clip(CircleShape)
                .clickable(onClick = onAccount)
                .semantics {
                    contentDescription = if (hasUpdate) "Switch library or open settings, an update is ready" else "Switch library or open settings"
                }
                .heightIn(min = 44.dp)
                .padding(start = 12.dp, end = 8.dp),
            Arrangement.spacedBy(2.dp),
            Alignment.CenterVertically,
        ) {
            Icon(switcherIcon, colors.ink, 20.dp)
            Icon(R.drawable.ic_switch_vertical, colors.soft, 14.dp)
        }
        if (hasUpdate) {
            Box(
                Modifier.align(Alignment.TopEnd).padding(1.dp).size(11.dp)
                    .background(Color(0xFFE5484D), CircleShape)
                    .border(1.5.dp, colors.page, CircleShape),
            )
        }
    }
}

/** Fades a page out as it scrolls under the status bar, using an offscreen layer only for that narrow top strip. */
fun Modifier.fadeUnderStatusBar(topInset: Float) = drawWithCache {
    val endY = (topInset + 12) * density
    val startY = (topInset - 14).coerceAtLeast(0f) * density
    val paint = Paint()
    val strip = Rect(0f, 0f, size.width, endY)
    val fade = Brush.verticalGradient(listOf(Color.Transparent, Color.Black), startY = startY, endY = endY)
    onDrawWithContent {
        if (endY <= 0f) {
            drawContent()
            return@onDrawWithContent
        }
        drawContext.canvas.withSaveLayer(strip, paint) {
            clipRect(bottom = endY) { this@onDrawWithContent.drawContent() }
            drawRect(fade, size = Size(size.width, endY), blendMode = BlendMode.DstIn)
        }
        clipRect(top = endY) { this@onDrawWithContent.drawContent() }
    }
}
