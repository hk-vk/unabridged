package io.github.hkvk.unabridged.ui.welcome

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.unit.dp
import io.github.hkvk.unabridged.R
import io.github.hkvk.unabridged.ui.kit.BookCover
import io.github.hkvk.unabridged.ui.kit.SMALL_COVER
import io.github.hkvk.unabridged.ui.kit.SoftOut
import io.github.hkvk.unabridged.ui.kit.rememberCover
import kotlin.math.ceil
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

/** Paintings from Standard Ebooks' covers (CC0, https://standardebooks.org), with the titles of the website's link preview. */
private val classics = listOf(
    R.drawable.wall_the_secret_garden,
    R.drawable.wall_the_call_of_the_wild,
    R.drawable.wall_a_room_with_a_view,
    R.drawable.wall_little_women,
    R.drawable.wall_wuthering_heights,
    R.drawable.wall_pride_and_prejudice,
    R.drawable.wall_treasure_island,
    R.drawable.wall_frankenstein,
    R.drawable.wall_jane_eyre,
    R.drawable.wall_the_wind_in_the_willows,
    R.drawable.wall_the_war_of_the_worlds,
    R.drawable.wall_mrs_dalloway,
)

/** How many of the listener's own books the wall has room for. */
val WALL_BOOKS = classics.size

/** The wall is drawn for a window this wide and grows with it. */
private const val DRAWN_FOR_DP = 393f
private const val COVER_DP = 150f
private const val STEP_DP = 164f
private const val TILT = 8.5f

/** How far above the foot of the wall the point it is tilted around lies. */
private const val PIVOT_DP = 294f
private const val RISE_DP = 560f
private const val RISE_MS = 1_200
private const val COVER_RISE_MS = 760

/** With less room than this only the feet of the covers would show. */
private const val LEAST_DP = 170f

/** Where a cover hangs, from the left and from the foot of the wall up. */
private class Hung(val index: Int, val left: Float, val foot: Float, val delayMs: Int)

/**
 * A tilted wall of covers that ends above the words below it. [own] are the listener's
 * books, which turn over the classics one by one as their covers arrive.
 */
@Composable
fun CoverWall(own: List<String>, fromSplash: Boolean, lifted: () -> Float, modifier: Modifier = Modifier) {
    val resources = LocalResources.current
    val pictures by produceState<List<ImageBitmap>?>(null) {
        value = withContext(Dispatchers.Default) {
            val options = BitmapFactory.Options().apply { inPreferredConfig = Bitmap.Config.RGB_565 }
            classics.mapNotNull { BitmapFactory.decodeResource(resources, it, options)?.asImageBitmap() }
        }
    }
    val rise = rememberRise(pictures != null, fromSplash)
    val drawn = pictures ?: return
    BoxWithConstraints(modifier.clearAndSetSemantics {}) {
        val height = maxHeight.value
        if (height < LEAST_DP) return@BoxWithConstraints
        val scale = (maxWidth.value / DRAWN_FOR_DP).coerceIn(0.9f, 1.35f)
        val hung = remember(maxWidth, maxHeight) { hang(maxWidth.value / scale, height / scale) }
        Box(
            Modifier.fillMaxSize().graphicsLayer {
                rotationZ = TILT
                transformOrigin = TransformOrigin(0.5f, 1 - PIVOT_DP * scale / height)
                translationY = -lifted() * (size.height + COVER_DP * density)
            },
        ) {
            hung.forEach { cover ->
                val shape = RoundedCornerShape((9 * scale).dp)
                Box(
                    Modifier.offset((cover.left * scale).dp, (height - (cover.foot + COVER_DP) * scale).dp).size((COVER_DP * scale).dp).graphicsLayer {
                        val risen = SoftOut.transform(((rise.value * RISE_MS - cover.delayMs) / COVER_RISE_MS).coerceIn(0f, 1f))
                        translationY = (1 - risen) * RISE_DP * density
                        shadowElevation = 9 * density
                        this.shape = shape
                        clip = true
                    },
                ) {
                    Image(drawn[cover.index], null, Modifier.fillMaxSize())
                    own.getOrNull(cover.index)?.let { OwnCover(it, cover.index) }
                }
            }
        }
    }
}

@Composable
private fun OwnCover(bookId: String, index: Int) {
    val arrived = rememberCover(bookId, SMALL_COVER) != null
    val shown by animateFloatAsState(if (arrived) 1f else 0f, tween(480, delayMillis = index * 110), label = "own cover")
    if (arrived) BookCover(bookId, 0.dp, Modifier.fillMaxSize().graphicsLayer { alpha = shown })
}

/** From 0, with the covers below, to 1, once they all hang. It starts when they are [ready] to be drawn. */
@Composable
private fun rememberRise(ready: Boolean, fromSplash: Boolean): Animatable<Float, *> {
    var hangs by rememberSaveable { mutableStateOf(!fromSplash) }
    val rise = remember { Animatable(if (hangs) 1f else 0f) }
    LaunchedEffect(ready) {
        if (!ready || hangs) return@LaunchedEffect
        hangs = true
        rise.animateTo(1f, tween(RISE_MS, SPLASH_LEAVES_MS, LinearEasing))
    }
    return rise
}

/** Covers for a wall of this size. Each column ends a little higher than the one before, so the words keep their room. */
private fun hang(width: Float, height: Float): List<Hung> = buildList {
    val columns = ceil((width + 92) / STEP_DP).toInt()
    // The tilt opens a gap at the top left, which one more column fills.
    for (column in -1 until columns) {
        val foot = when (column) {
            -1 -> 24f + 2 * STEP_DP
            0 -> 24f
            1 -> 90f
            else -> 140f + (column - 2) * 24f
        }
        val rows = ceil((height - foot + 60) / STEP_DP).toInt()
        repeat(rows.coerceAtLeast(0)) { row ->
            val index = Math.floorMod(row * 3 + if (column < 3) column else column * 5, classics.size)
            add(Hung(index, -52 + column * STEP_DP, foot + row * STEP_DP, row * 50 + (column + 1) * 60))
        }
    }
}
