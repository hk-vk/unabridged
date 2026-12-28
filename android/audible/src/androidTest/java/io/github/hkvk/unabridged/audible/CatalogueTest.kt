package io.github.hkvk.unabridged.audible

import androidx.test.platform.app.InstrumentationRegistry
import java.io.File
import java.time.LocalDate
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.last
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import mockwebserver3.MockResponse
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class CatalogueTest {
    private val context = InstrumentationRegistry.getInstrumentation().targetContext
    private val folder = File(context.cacheDir, "catalogue-test").apply { deleteRecursively() }
    private val fake = FakeAudible()
    private val scope = CoroutineScope(SupervisorJob())

    @After
    fun stop() {
        scope.cancel()
        fake.close()
        folder.deleteRecursively()
    }

    private suspend fun signedIn(): Audible {
        val secrets = File(folder, "secrets").apply { mkdirs() }
        return Audible(context, File(folder, "files"), secrets, scope).also {
            it.account.first { account -> account == Account.SignedOut }
            it.begin(Store("us", "United States"))
            it.finishSignIn(REDIRECT).join()
            it.library.books.first { books -> books != null }
        }
    }

    private fun test(work: suspend () -> Unit) = runBlocking { withTimeout(30_000) { work() } }

    @Test
    fun exploreAndNewReleasesOpenOffline() = test {
        val yesterday = LocalDate.now().minusDays(1)
        val genres = fixture("categories.json")
        fake.answers["/1.0/catalog/categories"] = ok(genres)
        fake.answers["/1.0/catalog/products"] = ok(
            """{"products":[{"asin":"A1","title":"One","release_date":"$yesterday","language":"english"},
                {"asin":"A2","title":"Two","release_date":"$yesterday","language":"german"}]}""",
        )
        val catalogue = signedIn().catalogue
        val explore = catalogue.explore().last()
        assertEquals("One", explore.picks.single().book.title)
        assertTrue(explore.genres.isNotEmpty())
        val releases = catalogue.releases(ReleaseOrder.Newest).last()
        assertEquals(listOf("One", "Two"), releases.map { it.title })

        fake.close()
        assertEquals(explore, catalogue.explore().last())
        assertEquals(releases, catalogue.releases(ReleaseOrder.Newest).last())
    }

    @Test
    fun aBookHasItsDetailsAndItsPdf() = test {
        val catalogue = signedIn().catalogue
        assertEquals("The Hobbit", catalogue.details(HOBBIT).first().title)
        fake.answers["/1.0/library/$HOBBIT"] = ok(fixture("library_item.json"))
        assertFalse(catalogue.details(HOBBIT).last().summary.isEmpty())

        fake.answers["/companion-file/$HOBBIT"] = MockResponse(body = "%PDF-1.7 maps")
        assertEquals("%PDF-1.7 maps", catalogue.companionPdf(HOBBIT).readText())
    }
}
