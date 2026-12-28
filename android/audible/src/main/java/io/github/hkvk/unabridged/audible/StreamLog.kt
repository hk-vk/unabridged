package io.github.hkvk.unabridged.audible

import android.util.Log
import io.github.hkvk.unabridged.audible.bridge.StreamCost

/** Says how long a stage of streaming took. Only times, sizes and counts, and never which book. */
fun logStream(stage: String) {
    Log.i("UnabridgedStream", stage)
}

internal fun StreamCost.traffic() = "$requests requests and ${bytes / 1000u} KB so far"
