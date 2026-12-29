package io.github.hkvk.unabridged.playback

import androidx.annotation.DrawableRes
import io.github.hkvk.unabridged.R
import kotlin.math.roundToInt

/** The speeds in the player's sheet. Any other can be reached in small steps. */
val SPEEDS = listOf(0.75f, 1f, 1.1f, 1.25f, 1.5f, 1.75f, 2f, 2.5f)

const val SPEEDS_FROM = 0.5f
const val SPEEDS_TO = 3f

/** One small step slower or quicker than [speed]. */
fun steppedSpeed(speed: Float, quicker: Boolean): Float = (((speed * 20).roundToInt() + if (quicker) 1 else -1) / 20f).coerceIn(SPEEDS_FROM, SPEEDS_TO)

/** The speeds the button in the system's media controls goes through, each with its picture. */
enum class Speed(val value: Float, @DrawableRes val icon: Int) {
    Slower(0.75f, R.drawable.ic_speed_075),
    Normal(1f, R.drawable.ic_speed_100),
    Quicker(1.25f, R.drawable.ic_speed_125),
    Quick(1.5f, R.drawable.ic_speed_150),
    Double(2f, R.drawable.ic_speed_200),
    Fastest(2.5f, R.drawable.ic_speed_250),
    ;

    companion object {
        /** Null for a speed without a picture. */
        fun of(value: Float): Speed? = entries.find { it.value == value }

        /** The next one quicker than [value], starting over after the last. */
        fun after(value: Float): Speed = entries.find { it.value > value } ?: entries.first()
    }
}

/** "1.25×", without needless zeros. */
fun speedName(speed: Float): String = speed.toString().removeSuffix(".0") + "×"
