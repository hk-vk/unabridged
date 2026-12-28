package io.github.hkvk.unabridged.audible

import kotlinx.coroutines.flow.toList
import kotlinx.coroutines.test.runTest
import kotlinx.serialization.builtins.serializer
import org.junit.Assert.assertEquals
import org.junit.Assert.assertThrows
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

private const val HOUR = 60 * 60_000L

class KeptAnswerTest {
    @get:Rule
    val folder = TemporaryFolder()

    private var time = 5 * HOUR
    private var answer: () -> Answer<String> = { Answer("first") }

    private fun ask(instead: String? = null) = keptAnswer(
        SavedJson(folder.root.resolve("answer.json"), Dated.serializer(String.serializer())), { time }, instead,
    ) { answer() }

    private fun offline(): Answer<String> = throw AudibleException(Problem.Offline, "")

    @Test
    fun `what was kept shows first, and is fetched again after an hour`() = runTest {
        assertEquals(listOf("first"), ask().toList())
        answer = { Answer("second") }
        assertEquals(listOf("first"), ask().toList())
        time += HOUR
        assertEquals(listOf("first", "second"), ask().toList())
        assertEquals(listOf("second"), ask().toList())
    }

    @Test
    fun `what was kept opens offline`() = runTest {
        ask().toList()
        time += 100 * HOUR
        answer = ::offline
        assertEquals(listOf("first"), ask().toList())
    }

    @Test
    fun `offline with nothing kept is a problem, unless something else can be shown`() = runTest {
        answer = ::offline
        assertThrows(AudibleException::class.java) { kotlinx.coroutines.runBlocking { ask().toList() } }
        assertEquals(listOf("library"), ask(instead = "library").toList())
    }

    @Test
    fun `half an answer shows only when there is nothing better, and is asked for again`() = runTest {
        answer = { Answer("half", complete = false) }
        assertEquals(listOf("half"), ask().toList())
        answer = { Answer("whole") }
        assertEquals(listOf("whole"), ask().toList())
        time += HOUR
        answer = { Answer("half", complete = false) }
        assertEquals(listOf("whole"), ask().toList())
    }

    @Test
    fun `a clock set back doesn't keep an old answer for good`() = runTest {
        ask().toList()
        time -= 2 * HOUR
        answer = { Answer("second") }
        assertEquals(listOf("first", "second"), ask().toList())
    }
}
