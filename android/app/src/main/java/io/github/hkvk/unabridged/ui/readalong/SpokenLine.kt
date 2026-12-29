package io.github.hkvk.unabridged.ui.readalong

import android.os.Build
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.text.BasicText
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.BlurEffect
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.TileMode
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.unit.dp
import io.github.hkvk.unabridged.readalong.LinesAhead
import io.github.hkvk.unabridged.readalong.engine.TimedLine
import io.github.hkvk.unabridged.theme.BookColors
import io.github.hkvk.unabridged.ui.kit.calmScreen
import io.github.hkvk.unabridged.ui.kit.lerp
import kotlin.math.roundToInt

private const val HEARD = 0.62f
private const val AHEAD = 0.46f

/** While the listener looks around, everything is easy to read. */
private const val BROWSED = 0.78f

/** Words of the spoken line that are still to come. */
private const val UNLIT = 0.5f

private const val FADE_MS = 260
private const val REVEAL_MS = 420

enum class When { Heard, Now, Ahead }

/** One line of the book. [litTo] says how many of its letters are spoken, or is null when the whole line lights up at once. */
@Composable
fun SpokenLine(
    line: TimedLine,
    moment: When,
    browsing: Boolean,
    veil: LinesAhead,
    litTo: (() -> Float)?,
    style: TextStyle,
    colors: BookColors,
    onClick: () -> Unit,
    onLongClick: () -> Unit,
    /** Null where a second tap means nothing, which lets a single tap act at once. */
    onDoubleClick: (() -> Unit)?,
    modifier: Modifier = Modifier,
) {
    var layout by remember { mutableStateOf<TextLayoutResult?>(null) }
    val light by animateFloatAsState(
        when {
            moment == When.Now -> 1f
            browsing -> BROWSED
            moment == When.Heard -> HEARD
            else -> AHEAD
        },
        tween(FADE_MS), label = "light",
    )
    val shown by animateFloatAsState(if (moment == When.Ahead && veil != LinesAhead.Show) 0f else 1f, tween(REVEAL_MS), label = "shown")
    val veiled = moment == When.Ahead && veil != LinesAhead.Show
    Box(
        Modifier.fillMaxWidth()
            .combinedClickable(null, null, onLongClickLabel = "Change the text", onLongClick = onLongClick, onDoubleClick = onDoubleClick, onClickLabel = "Play from here", onClick = onClick)
            .then(modifier)
            .drawBehind { layout?.let { if (shown < 1) drawVeil(veil, line, it, colors.onField, 1 - shown) } },
    ) {
        BasicText(
            line.text,
            Modifier.fillMaxWidth()
                .calmScreen()
                .graphicsLayer {
                    alpha = light * lerp(textUnder(veil), 1f, shown)
                    renderEffect = if (veil == LinesAhead.Blurred && shown < 1 && BLURS) {
                        // Quantise to half-dp steps so revealing a line doesn't allocate dozens of distinct blur shaders.
                        val step = ((1 - shown) * 14f).roundToInt()
                        if (step > 0) BlurEffect(step * 0.5f * density, step * 0.5f * density, TileMode.Decal) else null
                    } else null
                }
                .drawWithContent {
                    val text = layout
                    if (litTo == null || text == null) drawContent()
                    else drawLit(text, litTo(), colors.onField, colors.glow, colors.onField.copy(alpha = UNLIT))
                }
                .then(if (veiled) Modifier.clearAndSetSemantics { contentDescription = "Hidden upcoming line" } else Modifier),
            style.copy(color = colors.onField),
            onTextLayout = { layout = it },
        )
    }
}

private val BLURS = Build.VERSION.SDK_INT >= Build.VERSION_CODES.S

/** How much of the words themselves shows while they are hidden. */
private fun textUnder(veil: LinesAhead): Float = when (veil) {
    LinesAhead.Show -> 1f
    LinesAhead.Blurred -> if (BLURS) 1f else 0.3f
    LinesAhead.Faded -> 0.3f
    LinesAhead.Dots, LinesAhead.Blocks, LinesAhead.Hidden -> 0f
}

/** A dot for each letter or a bar for each word, where they will be. */
private fun DrawScope.drawVeil(veil: LinesAhead, line: TimedLine, layout: TextLayoutResult, color: Color, amount: Float) {
    if (veil != LinesAhead.Dots && veil != LinesAhead.Blocks) return
    var start = 0
    for (word in line.words) {
        val end = start + word.text.length
        if (end > layout.layoutInput.text.length) return
        if (veil == LinesAhead.Dots) {
            for (letter in start until end) {
                val box = layout.getBoundingBox(letter)
                drawCircle(color, box.height * 0.045f, Offset(box.center.x, box.top + box.height * 0.56f), 0.42f * amount)
            }
        } else {
            val first = layout.getBoundingBox(start)
            val right = layout.getBoundingBox(end - 1).right
            val height = first.height * 0.5f
            if (right > first.left) drawRoundRect(
                color, Offset(first.left, first.top + first.height * 0.3f), Size(right - first.left, height), CornerRadius(height * 0.35f), alpha = 0.16f * amount,
            )
        }
        start = end + 1
    }
}
