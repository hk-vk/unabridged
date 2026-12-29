package io.github.hkvk.unabridged.readalong.engine

import kotlin.math.sqrt

private const val STEP = SPEECH_RATE / 50
private const val PAUSE_STEPS = 12
private const val SEARCHED = SPEECH_RATE * 6

/** Quieter than any narration. Whisper makes up words for such audio. */
private const val SILENCE = 0.002f

/** Where to end audio that goes on: the quietest quarter of a second in its last six, so no word is cut in two. */
internal fun quietestEnd(samples: FloatArray): Int {
    val steps = samples.size / STEP
    val first = ((samples.size - SEARCHED) / STEP).coerceAtLeast(0)
    if (first == 0 || steps - first <= PAUSE_STEPS) return samples.size
    val loudness = FloatArray(steps - first) { energy(samples, (first + it) * STEP, (first + it + 1) * STEP) }
    val quietest = (0..loudness.size - PAUSE_STEPS).minBy { at -> (at until at + PAUSE_STEPS).sumOf { loudness[it].toDouble() } }
    return (first + quietest + PAUSE_STEPS / 2) * STEP
}

internal fun isSilent(samples: FloatArray, count: Int = samples.size): Boolean =
    count <= 0 || sqrt(energy(samples, 0, count) / count) < SILENCE

private fun energy(samples: FloatArray, from: Int, to: Int): Float {
    var sum = 0f
    for (index in from until to) sum += samples[index] * samples[index]
    return sum
}
