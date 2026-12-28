package io.github.hkvk.unabridged.readalong.engine

import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.cos
import kotlin.math.sin

/** The rate every speech model listens at. */
const val SPEECH_RATE = 16_000

/** Brings audio to [SPEECH_RATE] with the same windowed sinc as the desktop app. */
internal class Resampler(private val rate: Int) {
    private val filters = Array(PHASES) { phase -> filter(phase.toDouble() / PHASES) }

    fun resample(input: FloatArray, count: Int = input.size): FloatArray {
        if (rate == SPEECH_RATE) return if (count == input.size) input else input.copyOf(count)
        val step = rate.toDouble() / SPEECH_RATE
        return FloatArray((count.toLong() * SPEECH_RATE / rate).toInt()) { index ->
            val position = index * step
            val center = position.toInt()
            val filter = filters[((position - center) * PHASES).toInt()]
            var sum = 0f
            var weight = 0f
            for (tap in 0 until TAPS) {
                val at = center - RADIUS + 1 + tap
                if (at in 0 until count) {
                    sum += input[at] * filter[tap]
                    weight += filter[tap]
                }
            }
            if (weight == 0f) 0f else sum / weight
        }
    }

    private fun filter(fraction: Double): FloatArray {
        val cutoff = minOf(SPEECH_RATE.toDouble() / rate, 1.0) * 0.92
        return FloatArray(TAPS) { tap ->
            val distance = fraction - (tap - RADIUS + 1)
            val x = PI * distance * cutoff
            val sinc = if (abs(x) < 1e-10) 1.0 else sin(x) / x
            (sinc * (0.5 + 0.5 * cos(PI * distance / RADIUS))).toFloat()
        }
    }

    private companion object {
        const val PHASES = 256
        const val RADIUS = 8
        const val TAPS = RADIUS * 2
    }
}
