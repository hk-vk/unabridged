package io.github.hkvk.unabridged.ui.sheet

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.Orientation
import androidx.compose.foundation.gestures.draggable
import androidx.compose.foundation.gestures.rememberDraggableState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.nestedscroll.NestedScrollConnection
import androidx.compose.ui.input.nestedscroll.NestedScrollSource
import androidx.compose.ui.input.nestedscroll.nestedScroll
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.semantics.dismiss
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.paneTitle
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.Velocity
import androidx.compose.ui.unit.dp
import io.github.hkvk.unabridged.theme.BookColors
import io.github.hkvk.unabridged.theme.PageColors
import io.github.hkvk.unabridged.theme.Type
import io.github.hkvk.unabridged.ui.kit.ButtonColors
import io.github.hkvk.unabridged.ui.kit.Text
import io.github.hkvk.unabridged.ui.kit.forButtons

/** A sheet wears the book's colours over the player and the page's over a page. */
@Immutable
data class SheetColors(
    val sheet: Color,
    val text: Color,
    val fill: Color,
    val track: Color,
    /** The chosen row or tile, and the text on it. */
    val chosen: Color,
    val onChosen: Color,
)

fun BookColors.forSheet() = SheetColors(
    sheet = panel,
    text = onField,
    fill = fill,
    track = track,
    chosen = light,
    onChosen = onLight,
)

fun SheetColors.forButtons() = ButtonColors(chosen, onChosen, fill, text)

fun PageColors.forSheet() = SheetColors(raised, ink, fill, fill, solid, onSolid)

/** Room below the screen's edge, so a sheet pulled up too far never shows its end. */
private const val SPARE = 60

@Composable
fun SheetHost(
    state: SheetState,
    title: String,
    colors: SheetColors,
    note: String = "",
    headerEnd: (@Composable () -> Unit)? = null,
    content: @Composable ColumnScope.() -> Unit,
) {
    val density = LocalDensity.current
    val tallest = with(density) { LocalWindowInfo.current.containerSize.height.toDp() } * 0.86f
    Box(Modifier.fillMaxSize(), Alignment.BottomCenter) {
        Box(
            Modifier.fillMaxSize()
                .drawBehind { drawRect(Color.Black, alpha = 0.5f * state.open.coerceAtMost(1f)) }
                .clickable(null, null, enabled = state.isUp, onClickLabel = "Close") { state.hide() },
        )
        val shape = RoundedCornerShape(topStart = 34.dp, topEnd = 34.dp)
        Column(
            Modifier
                .widthIn(max = 560.dp)
                .fillMaxWidth()
                .graphicsLayer { translationY = (1 - state.open) * (size.height - SPARE * density.density) + SPARE * density.density }
                .onSizeChanged { state.heightPx = it.height.toFloat() }
                .clip(shape)
                .background(colors.sheet)
                .draggable(
                    rememberDraggableState(state::drag),
                    Orientation.Vertical,
                    onDragStopped = { state.release(it) },
                )
                .semantics {
                    paneTitle = title
                    dismiss { state.hide(); true }
                }
                .nestedScroll(remember(state) { PullDownToClose(state) })
                .pointerInput(state.isUp) {
                    if (!state.isUp) {
                        awaitPointerEventScope {
                            while (true) awaitPointerEvent(PointerEventPass.Initial).changes.forEach { it.consume() }
                        }
                    }
                }
                .padding(start = 14.dp, end = 14.dp, top = 10.dp, bottom = SPARE.dp)
                .navigationBarsPadding()
                .heightIn(max = tallest)
                .padding(bottom = 16.dp),
        ) {
            Box(Modifier.align(Alignment.CenterHorizontally).size(34.dp, 4.dp).background(colors.text.copy(alpha = 0.4f), CircleShape))
            Row(
                Modifier.fillMaxWidth().padding(start = 12.dp, end = 12.dp, top = 14.dp, bottom = 12.dp),
                Arrangement.SpaceBetween,
                Alignment.CenterVertically,
            ) {
                Text(title, Type.sheetTitle, Modifier.semantics { heading() }, colors.text)
                when {
                    headerEnd != null -> headerEnd()
                    note.isNotEmpty() -> Text(note, Type.small.copy(fontFeatureSettings = "tnum"), color = colors.text.copy(alpha = 0.76f))
                }
            }
            content()
        }
    }
}

/** Lets a list scroll first, and hands the pull to the sheet once the list is at its top. */
private class PullDownToClose(private val state: SheetState) : NestedScrollConnection {
    private var pulling = false

    override fun onPreScroll(available: Offset, source: NestedScrollSource): Offset {
        if (!pulling || source != NestedScrollSource.UserInput) return Offset.Zero
        if (available.y < 0) {
            val leftPx = ((1f - state.open).coerceAtLeast(0f)) * state.heightPx
            if (leftPx <= 0f || -available.y >= leftPx) {
                if (leftPx > 0f) state.drag(-leftPx)
                pulling = false
                state.stay()
                return Offset(0f, -leftPx)
            }
        }
        state.drag(available.y)
        return available
    }

    override fun onPostScroll(consumed: Offset, available: Offset, source: NestedScrollSource): Offset {
        if (available.y <= 0 || source != NestedScrollSource.UserInput) return Offset.Zero
        pulling = true
        state.drag(available.y)
        return available
    }

    override suspend fun onPreFling(available: Velocity): Velocity {
        if (!pulling) return Velocity.Zero
        pulling = false
        state.release(available.y)
        return available
    }
}
