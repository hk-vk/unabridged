package io.github.hkvk.unabridged.audible

import io.github.hkvk.unabridged.audible.bridge.SoundQuality as BridgeQuality

/** How good, and how big, a download is. Streaming always takes the best. */
enum class SoundQuality(internal val bytesPerMs: Int, internal val bridge: BridgeQuality) {
    /** Audible's usual 128 kbit/s. */
    High(16, BridgeQuality.HIGH),

    /** 64 kbit/s, which is fine for speech. */
    Standard(8, BridgeQuality.STANDARD),
}
