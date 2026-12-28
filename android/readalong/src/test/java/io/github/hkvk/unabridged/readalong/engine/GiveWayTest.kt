package io.github.hkvk.unabridged.readalong.engine

import java.io.IOException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.awaitCancellation
import kotlinx.coroutines.cancelAndJoin
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import kotlinx.coroutines.yield
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Test

class GiveWayTest {
    private val buffering = MutableStateFlow(false)

    @Test
    fun workStopsWhenThePlayerStartsBuffering() = test {
        assertNull(givingWay(buffering) {
            buffering.value = true
            awaitCancellation()
        })
    }

    @Test
    fun workWaitsUntilThePlayerHasEnough() = test {
        buffering.value = true
        var started = false
        val work = launch { givingWay(buffering) { started = true } }
        yield()
        assertFalse(started)
        buffering.value = false
        work.join()
        assertEquals(true, started)
    }

    @Test
    fun problemsStillReachTheCaller() {
        assertThrows(IOException::class.java) { test { givingWay(buffering) { throw IOException() } } }
    }

    @Test
    fun cancellingTheCallerIsNotTakenForGivingWay() = test {
        var wentOn = false
        val caller = launch {
            givingWay(buffering) { awaitCancellation() }
            wentOn = true
        }
        yield()
        caller.cancelAndJoin()
        assertFalse(wentOn)
    }

    private fun test(block: suspend CoroutineScope.() -> Unit) = runBlocking { withTimeout(5_000, block) }
}
