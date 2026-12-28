package io.github.hkvk.unabridged.readalong.engine

import java.io.IOException
import kotlin.coroutines.EmptyCoroutineContext
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.awaitCancellation
import kotlinx.coroutines.cancelAndJoin
import kotlinx.coroutines.launch
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Test

class GiveWayTest {
    private val never: suspend () -> Unit = { awaitCancellation() }

    @Test
    fun `work that nothing gets in the way of is finished`() = runTest {
        assertEquals("done", givingWay(EmptyCoroutineContext, never) { "done" })
    }

    @Test
    fun `any one reason stops the work`() = runTest {
        val reason = CompletableDeferred<Unit>()
        assertNull(givingWay(EmptyCoroutineContext, never, { reason.await() }) {
            reason.complete(Unit)
            awaitCancellation()
        })
    }

    @Test
    fun `problems still reach the caller`() {
        assertThrows(IOException::class.java) {
            runTest { givingWay(EmptyCoroutineContext, never) { throw IOException() } }
        }
    }

    @Test
    fun `cancelling the caller is not taken for giving way`() = runTest {
        var wentOn = false
        val caller = launch {
            givingWay(EmptyCoroutineContext, never) { awaitCancellation() }
            wentOn = true
        }
        runCurrent()
        caller.cancelAndJoin()
        assertFalse(wentOn)
    }
}
