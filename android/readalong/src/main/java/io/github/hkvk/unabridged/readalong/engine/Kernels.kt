package io.github.hkvk.unabridged.readalong.engine

import java.io.File

/** The same engine built for different processors. A process can load only one. */
enum class Kernels(internal val library: String) {
    Plain("readalong"),

    /** Uses the eight-bit dot product and half-precision instructions, which older processors lack. */
    DotProduct("readalong-dotprod");

    companion object {
        fun best(): Kernels {
            val features = File("/proc/cpuinfo").useLines { lines ->
                lines.firstOrNull { it.startsWith("Features") }.orEmpty().split(' ')
            }
            return if ("asimddp" in features && "asimdhp" in features) DotProduct else Plain
        }
    }
}
