package io.github.hkvk.unabridged.audible

import androidx.test.platform.app.InstrumentationRegistry
import java.io.File
import java.time.Instant
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import mockwebserver3.MockResponse
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

private const val MINUTE = 60_000L

/** Places and marks through the real library, against a made-up Audible. */
class ListeningTest {
    private val context = InstrumentationRegistry.getInstrumentation().targetContext
    private val folder = File(context.cacheDir, "listening-test").apply { deleteRecursively() }
    private val secrets = File(folder, "secrets").apply { mkdirs() }
    private val fake = FakeAudible()
    private var scope = CoroutineScope(SupervisorJob())

    @After
    fun stop() {
        scope.cancel()
        fake.close()
        folder.deleteRecursively()
    }

    private fun start(): Audible {
        scope.cancel()
        scope = CoroutineScope(SupervisorJob())
        return Audible(context, File(folder, "files"), secrets, scope)
    }

    private suspend fun signedIn(): Audible = start().also {
        it.account.first { account -> account == Account.SignedOut }
        it.begin(Store("us", "United States"))
        it.finishSignIn(REDIRECT).join()
        it.library.books.first { books -> books != null }
    }

    private fun test(work: suspend () -> Unit) = runBlocking { withTimeout(30_000) { work() } }

    private suspend fun waitUntil(isSo: () -> Boolean) {
        while (!isSo()) delay(50)
    }

    @Test
    fun aPlaceHeardOfflineReachesAudibleAfterARestart() = test {
        val audible = signedIn()
        fake.answers["/1.0/annotations/lastpositions"] = MockResponse(code = 503)
        audible.listening.heard(HOBBIT, 5 * MINUTE, now = true)
        val kept = File(folder, "files").walk().first { it.name == "places.json" }
        waitUntil { kept.readText().contains("300000") }
        assertTrue(fake.places.isEmpty())

        fake.answers.clear()
        start().account.first { it is Account.SignedIn }
        waitUntil { fake.places[HOBBIT] == 5 * MINUTE }
    }

    @Test
    fun anotherDevicesPlaceIsAskedAboutBeforeItIsReplaced() = test {
        val listening = signedIn().listening
        listening.heard(HOBBIT, 5 * MINUTE, now = true)
        waitUntil { fake.places[HOBBIT] == 5 * MINUTE }

        fake.places[HOBBIT] = 90 * MINUTE
        listening.heard(HOBBIT, 6 * MINUTE, now = true)
        val there = listening.elsewhere.first { HOBBIT in it }.getValue(HOBBIT)
        assertEquals(90 * MINUTE, there.positionMs)
        assertEquals(Instant.parse("2026-01-02T03:04:05.6Z").toEpochMilli(), there.heardAt)
        assertEquals(90 * MINUTE, fake.places[HOBBIT])

        listening.stay(HOBBIT, 6 * MINUTE)
        waitUntil { fake.places[HOBBIT] == 6 * MINUTE }
    }

    @Test
    fun aFinishedMarkGoesBothWays() = test {
        val library = signedIn().library
        library.setFinished(HOBBIT, true)
        assertTrue(library.books.value!!.first { it.asin == HOBBIT }.finished)
        waitUntil { fake.marks[HOBBIT] == true }

        fake.marks[HOBBIT] = false
        library.refresh(force = true)
        // The mark leaves the queue once it has read back, and until then the choice made here stands.
        while (library.books.value!!.first { it.asin == HOBBIT }.finished) {
            delay(500)
            library.refresh(force = true)
        }
    }
}
