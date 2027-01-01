package io.github.hkvk.unabridged.audible

import io.github.hkvk.unabridged.audible.bridge.BookStream
import java.io.File
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import io.github.hkvk.unabridged.audible.bridge.Account as BridgeAccount

/** The book being played and the one before it. An open one needs no new licence to go on. */
private const val KEEP_OPEN = 2

/** Books played as they arrive. The Rust library keeps what was heard of the last few in [folder]. */
internal class Streams(private val account: BridgeAccount, private val folder: File) {
    /** Books open side by side, so one that is slow to open doesn't hold up another. */
    private class Slot {
        val opening = Mutex()
        var stream: BookStream? = null
    }

    private val slots = object : LinkedHashMap<String, Slot>(KEEP_OPEN, 0.75f, true) {
        override fun removeEldestEntry(eldest: Map.Entry<String, Slot>) = size > KEEP_OPEN
    }

    suspend fun of(asin: String): BookStream {
        val slot = synchronized(slots) { slots.getOrPut(asin, ::Slot) }
        return slot.opening.withLock {
            slot.stream ?: bridged { account.stream(asin, folder.path) }.also {
                slot.stream = it
                val cost = it.cost()
                logStream("opened: licence ${cost.licenseMs} ms, tables ${cost.tablesMs} ms, ${cost.traffic()}")
            }
        }
    }

    /** Lets go of a book that is on the phone now. */
    suspend fun forget(asin: String) {
        val slot = synchronized(slots) { slots.remove(asin) } ?: Slot()
        slot.opening.withLock {
            withContext(Dispatchers.IO) {
                folder.listFiles { file -> file.name.startsWith("$asin.") }?.forEach(File::delete)
            }
        }
    }

    /** Deletes cached stream files for books that are not open right now, making room for a download. */
    suspend fun evictIdle() {
        val active = synchronized(slots) { slots.keys.toSet() }
        withContext(Dispatchers.IO) {
            folder.listFiles().orEmpty().forEach { file ->
                val asin = file.name.substringBefore('.')
                if (asin !in active) file.delete()
            }
        }
    }
}
