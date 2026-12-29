package io.github.hkvk.unabridged.readalong.engine

import android.os.Process
import java.io.File

/** The same engine built for different processors. A process can load only one. */
enum class Kernels(internal val library: String) {
    Plain("readalong"),

    /** Uses the eight-bit dot product and half-precision instructions, which older processors lack. */
    DotProduct("readalong-dotprod");

    companion object {
        fun best(): Kernels {
            // 32-bit builds have only the plain engine, even on a processor that could do more.
            if (!Process.is64Bit()) return Plain
            val features = File("/proc/cpuinfo").useLines { lines ->
                lines.firstOrNull { it.startsWith("Features") }.orEmpty().split(' ')
            }
            return if ("asimddp" in features && "asimdhp" in features) DotProduct else Plain
        }
    }
}
