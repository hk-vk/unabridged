package io.github.hkvk.unabridged.audible

import androidx.test.platform.app.InstrumentationRegistry
import java.io.File
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import mockwebserver3.MockResponse
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class AudibleTest {
    private val context = InstrumentationRegistry.getInstrumentation().targetContext
    private val folder = File(context.cacheDir, "audible-test").apply { deleteRecursively() }
    private val secrets = File(folder, "secrets").apply { mkdirs() }
    private val fake = FakeAudible()
    private var scope = CoroutineScope(SupervisorJob())
    private val america = Store("us", "United States")

    @After
    fun stop() {
        scope.cancel()
        fake.close()
        folder.deleteRecursively()
    }

    /** The app as it starts, with whatever an earlier start left on the phone. */
    private fun start(): Audible {
        scope.cancel()
        scope = CoroutineScope(SupervisorJob())
        return Audible(context, File(folder, "files"), secrets, scope)
    }

    private fun test(work: suspend () -> Unit) = runBlocking { withTimeout(30_000) { work() } }

    private suspend fun signedIn(): Audible = start().also {
        it.account.first { account -> account == Account.SignedOut }
        it.begin(america)
        it.finishSignIn(REDIRECT).join()
    }

    @Test
    fun signsInAndStaysSignedInAfterARestart() = test {
        assertEquals(Account.SignedIn("Example Owner", america), signedIn().account.value)
        val again = start()
        assertEquals(Account.SignedIn("Example Owner", america), again.account.first { it != Account.Loading })
        assertEquals(1, fake.asked.count { it == "POST /auth/register" })
        val kept = secrets.listFiles()!!.single().readBytes()
        assertFalse(String(kept, Charsets.ISO_8859_1).contains("Atnr"))
    }

    @Test
    fun listsTheLibraryAndKeepsItForOffline() = test {
        val books = signedIn().library.books.first { it != null }!!
        assertEquals(listOf("The Hobbit", "Project Hail Mary"), books.map { it.title })
        assertEquals(662 * 60_000L, books[0].lengthMs)
        assertEquals(0.375f, books[0].progress)
        assertTrue(books[1].finished)

        fake.answers["/1.0/library"] = MockResponse(code = 404)
        assertEquals(books, start().library.books.first { it != null })
    }

    @Test
    fun aWrongAddressLeavesTheSignInOpen() = test {
        val audible = start()
        audible.account.first { it == Account.SignedOut }
        audible.begin(america)
        audible.finishSignIn("https://www.amazon.com/gp/help").join()
        assertEquals(SignIn.Waiting(america, Problem.WrongPage), audible.signIn.value)
        audible.finishSignIn(REDIRECT.replace(".com", ".de")).join()
        assertEquals(SignIn.Waiting(america, Problem.WrongStore), audible.signIn.value)
        assertTrue(fake.asked.isEmpty())
    }

    @Test
    fun aBusyAudibleCanBeAskedAgainWithTheSameAddress() = test {
        val audible = start()
        audible.account.first { it == Account.SignedOut }
        audible.begin(america)
        fake.answers["/auth/register"] = MockResponse(code = 503)
        audible.finishSignIn(REDIRECT).join()
        assertEquals(SignIn.Waiting(america, Problem.Busy), audible.signIn.value)
        fake.answers.remove("/auth/register")
        audible.retrySignIn().join()
        assertEquals(Account.SignedIn("Example Owner", america), audible.account.value)
    }

    @Test
    fun anAttemptGoesOnAfterAndroidClosedTheApp() = test {
        val before = start()
        before.account.first { it == Account.SignedOut }
        before.begin(america)

        val after = start()
        after.finishSignIn(REDIRECT).join()
        assertTrue(after.account.value is Account.SignedIn)
        assertEquals(SignIn.Idle, after.signIn.value)
    }

    @Test
    fun signingOutForgetsEverythingSecret() = test {
        val audible = signedIn()
        audible.signOut()
        assertEquals(Account.SignedOut, audible.account.value)
        assertNull(audible.library.books.value)
        assertTrue("POST /auth/deregister" in fake.asked)
        assertEquals(0, secrets.listFiles()!!.size)
        assertEquals(Account.SignedOut, start().account.first { it != Account.Loading })
    }

    @Test
    fun signingOutWorksOffline() = test {
        val audible = signedIn()
        fake.close()
        audible.signOut()
        assertEquals(Account.SignedOut, audible.account.value)
        assertEquals(0, secrets.listFiles()!!.size)
    }
}
