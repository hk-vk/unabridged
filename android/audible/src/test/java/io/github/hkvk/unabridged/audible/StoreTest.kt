package io.github.hkvk.unabridged.audible

import org.junit.Assert.assertEquals
import org.junit.Test

class StoreTest {
    private val america = Store("us", "United States")
    private val britain = Store("uk", "United Kingdom")
    private val india = Store("in", "India")
    private val stores = listOf(america, britain, india)

    @Test
    fun `the first country with a store wins`() {
        assertEquals(india, storeFor(listOf("in", "us", "GB"), stores))
        assertEquals(britain, storeFor(listOf("", null, "GB"), stores))
        assertEquals(india, storeFor(listOf("lk", "in", "US"), stores))
    }

    @Test
    fun `elsewhere it is the first store`() {
        assertEquals(america, storeFor(listOf("lk", null, ""), stores))
    }
}
