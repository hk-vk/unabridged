package io.github.hkvk.unabridged.audible

import android.media.MediaExtractor
import android.media.MediaFormat
import android.net.Uri
import androidx.media3.common.util.UnstableApi
import androidx.media3.datasource.DataSourceInputStream
import androidx.media3.datasource.DataSpec
import androidx.media3.datasource.DefaultDataSource
import androidx.test.platform.app.InstrumentationRegistry
import java.io.File
import java.nio.ByteBuffer
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test

/** Goes through Android's own job scheduler, so it uses the app's one [Audible]. */
@UnstableApi
class DownloadTest {
    private val context = InstrumentationRegistry.getInstrumentation().targetContext
    private val fake = FakeAudible()
    private lateinit var audible: Audible
    private lateinit var book: AudibleBook

    @Before
    fun signIn() = test {
        File(context.filesDir, "audible").deleteRecursively()
        val attempt = """{"store":"us","serial":"$SERIAL","verifier":"v"}"""
        SecretFile(File(context.noBackupFilesDir, "audible-sign-in")).save(attempt.toByteArray())
        audible = Audible.get(context)
        audible.finishSignIn(REDIRECT).join()
        book = audible.library.books.first { it != null }!!.first { it.asin == HOBBIT }
    }

    @After
    fun signOut() = test {
        audible.signOut()
        fake.close()
    }

    private fun test(work: suspend () -> Unit) = runBlocking { withTimeout(60_000) { work() } }

    private suspend fun reaches(state: (Download?) -> Boolean): Download? =
        audible.downloads.all.first { state(it[HOBBIT]) }[HOBBIT]

    @Test
    fun aPausedDownloadGoesOnAndEndsAsAPlayableFile() = test {
        audible.downloads.start(book)
        reaches { it is Download.Running }
        audible.downloads.pause(HOBBIT)
        assertTrue(reaches { it !is Download.Running } is Download.Paused)

        audible.downloads.start(book)
        reaches { it is Download.Done }
        val playable = audible.playable(book)
        assertEquals(listOf("Opening Credits", "Chapter 1"), playable.chapters.map { it.title })
        assertEquals(3_205_481, playable.lengthMs)

        val source = audible.dataSources(DefaultDataSource.Factory(context)).createDataSource()
        val start = DataSourceInputStream(source, DataSpec(Uri.parse(playable.uri))).use { it.readNBytes(12) }
        assertEquals("ftypM4B ", String(start, 4, 8))
        assertDecodes(audible.downloads.file(HOBBIT)!!)

        audible.downloads.delete(HOBBIT)
        assertFalse(HOBBIT in audible.downloads.all.value)
        assertEquals(null, audible.downloads.file(HOBBIT))
    }

    @Test
    fun aRefusedBookSaysSoAndWaitsToBeAskedAgain() = test {
        fake.answers["/1.0/content/$HOBBIT/licenserequest"] = ok(fixture("license_widevine.json"))
        audible.downloads.start(book)
        val paused = reaches { it is Download.Paused } as Download.Paused
        assertEquals(Problem.NotAvailable, paused.problem)
    }

    private fun assertDecodes(file: File) {
        val extractor = MediaExtractor().apply { setDataSource(file.path) }
        assertEquals(MediaFormat.MIMETYPE_AUDIO_AAC, extractor.getTrackFormat(0).getString(MediaFormat.KEY_MIME))
        extractor.selectTrack(0)
        assertTrue(extractor.readSampleData(ByteBuffer.allocate(64 * 1024), 0) > 0)
        extractor.release()
    }
}
