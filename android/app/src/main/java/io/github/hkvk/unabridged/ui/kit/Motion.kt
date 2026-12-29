package io.github.hkvk.unabridged.ui.kit

import androidx.compose.animation.core.CubicBezierEasing
import androidx.compose.animation.core.animate
import androidx.compose.animation.core.spring
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.State
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Modifier
import androidx.compose.ui.MotionDurationScale
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.preferredFrameRate
import androidx.compose.ui.unit.dp
import kotlin.math.PI
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

val SoftOut = CubicBezierEasing(0.23f, 1f, 0.32f, 1f)
val Swap = CubicBezierEasing(0.2f, 0f, 0f, 1f)

fun lerp(from: Float, to: Float, amount: Float): Float = from + (to - from) * amount

/** The part of a movement from [start] to [end], as 0 to 1, starting and stopping softly. */
fun part(amount: Float, start: Float, end: Float): Float {
    val at = ((amount - start) / (end - start)).coerceIn(0f, 1f)
    return at * at * (3 - 2 * at)
}

/**
 * A value that can follow a finger and then spring on from wherever it is with
 * the speed it had, so it can be caught and turned around at any point.
 */
@Stable
class Slide(
    initial: Float,
    private val scope: CoroutineScope,
    /** Seconds one swing would take without damping. */
    response: Float,
    damping: Float = 1f,
) {
    var value by mutableFloatStateOf(initial)
        private set
    var target by mutableFloatStateOf(initial)
        private set
    var velocity = 0f
        private set

    /** True while a finger holds it or a spring moves it. */
    var moving by mutableStateOf(false)
        private set

    private val spec = spring(damping, (2 * PI / response).let { (it * it).toFloat() }, 0.0005f)
    private var run: Job? = null

    fun follow(to: Float) {
        run?.cancel()
        moving = true
        velocity = 0f
        value = to
    }

    /** [overshoot] lets it swing past the target instead of stopping there. */
    fun go(to: Float, speed: Float = velocity, overshoot: Boolean = false) {
        run?.cancel()
        target = to
        // Turned around, it first runs on a little the way it was going. Stopping it there would show as a hitch.
        val fromBelow = value <= to
        moving = true
        run = scope.launch {
            animate(value, to, speed, spec) { at, v ->
                value = if (overshoot) at else if (fromBelow) at.coerceAtMost(to) else at.coerceAtLeast(to)
                velocity = v
            }
            velocity = 0f
            moving = false
        }
    }
}

/** How far the page underneath moves aside, as a share of its width. */
private const val ASIDE = 0.22f

/** A page that comes in over another one from the right, whole and solid, and leaves the same way. */
fun Modifier.pageOver(shown: () -> Float): Modifier = graphicsLayer {
    translationX = (1 - shown()) * size.width
    if (shown() in 0.001f..0.999f) {
        shape = MovingPage
        clip = true
        shadowElevation = 16 * density
    }
}

/** The page under it: it moves aside and dims as [covered] nears 1, and isn't drawn once it can't be seen. */
fun Modifier.pageUnder(covered: () -> Float): Modifier = graphicsLayer { translationX = -ASIDE * size.width * covered() }
    .drawWithContent {
        if (covered() >= 1f) return@drawWithContent
        drawContent()
        if (covered() > 0f) drawRect(Color.Black, alpha = 0.22f * covered())
    }

private val MovingPage = RoundedCornerShape(28.dp)

/**
 * Seconds that pass while [running], one step a frame, or a [calm] 30 a second for what moves as long as a book plays.
 * Stands still when the phone's animations are off.
 */
@Composable
fun frameClock(running: Boolean, calm: Boolean = false): State<Float> {
    val seconds = remember { mutableFloatStateOf(0f) }
    LaunchedEffect(running) {
        if (!running || !animationsOn()) return@LaunchedEffect
        var last = withFrameNanos { it }
        while (true) {
            val time = if (calm) calmFrame(last) else withFrameNanos { it }
            seconds.floatValue += (time - last) / 1e9f
            last = time
        }
    }
    return seconds
}

/** For what moves by [calmFrame], so it doesn't hold the screen at 120 frames a second. 60 still has a frame near each step. */
fun Modifier.calmScreen(): Modifier = preferredFrameRate(60f)

private const val CALM_STEP_NS = 1_000_000_000L / 30

/**
 * The frame to draw next for what moves all the while a book plays, after the one at [lastNs]. A phone may show 120
 * frames a second, and drawing each of them warms it. Everything that waits here shares the same 30 a second.
 */
suspend fun calmFrame(lastNs: Long): Long {
    delay(msToCalmStep(lastNs))
    return withFrameNanos { it }
}

internal fun msToCalmStep(frameNs: Long): Long = (CALM_STEP_NS - frameNs % CALM_STEP_NS) / 1_000_000 + 1

suspend fun animationsOn(): Boolean = currentCoroutineContext()[MotionDurationScale]?.scaleFactor != 0f
