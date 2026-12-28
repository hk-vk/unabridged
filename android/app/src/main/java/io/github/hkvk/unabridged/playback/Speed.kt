package io.github.hkvk.unabridged.playback

import androidx.annotation.DrawableRes
import io.github.hkvk.unabridged.R

/** The speeds on offer, each with its picture for the system's media controls. */
enum class Speed(val value: Float, @DrawableRes val icon: Int) {
    Slower(0.75f, R.drawable.ic_speed_075),
    Normal(1f, R.drawable.ic_speed_100),
    Quicker(1.25f, R.drawable.ic_speed_125),
    Quick(1.5f, R.drawable.ic_speed_150),
    Double(2f, R.drawable.ic_speed_200),
    Fastest(2.5f, R.drawable.ic_speed_250),
    ;

    /** The one after this, starting over after the last. */
    val next: Speed get() = entries[(ordinal + 1) % entries.size]

    companion object {
        fun of(value: Float): Speed = entries.find { it.value == value } ?: Normal
    }
}

/** "1.25×", without needless zeros. */
fun speedName(speed: Float): String = speed.toString().removeSuffix(".0") + "×"
