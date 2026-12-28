package io.github.hkvk.unabridged.audible

import io.github.hkvk.unabridged.audible.bridge.BookStream
import java.io.File
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import io.github.hkvk.unabridged.audible.bridge.Account as BridgeAccount

/** The book being played as it arrives. The Rust library keeps what was heard of the last few in [folder]. */
internal class Streams(private val account: BridgeAccount, private val folder: File) {
    private val opening = Mutex()
    private var open: Pair<String, BookStream>? = null

    suspend fun of(asin: String): BookStream = opening.withLock {
        open?.takeIf { it.first == asin }?.second
            ?: bridged { account.stream(asin, folder.path) }.also { open = asin to it }
    }

    /** Lets go of a book that is on the phone now. */
    suspend fun forget(asin: String) = opening.withLock {
        if (open?.first == asin) open = null
        withContext(Dispatchers.IO) {
            folder.listFiles { file -> file.name.startsWith("$asin.") }?.forEach(File::delete)
        }
    }
}
