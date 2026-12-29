package io.github.hkvk.unabridged.audible

import io.github.hkvk.unabridged.audible.bridge.BridgeException
import io.github.hkvk.unabridged.audible.bridge.httpStatus
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertThrows
import org.junit.Test

/** Needs the internet. Reads Audible's public catalogue without an account. */
class NetworkTest {
    @Test
    fun reachesAudibleOverTls() = runBlocking {
        assertEquals(200, httpStatus("https://api.audible.com/1.0/catalog/products?num_results=1").toInt())
    }

    @Test
    fun saysWhenItIsOffline() {
        assertThrows(BridgeException.Offline::class.java) { runBlocking { httpStatus("https://audible.invalid/") } }
    }
}
