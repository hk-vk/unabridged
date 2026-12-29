package io.github.hkvk.unabridged.audible

import android.app.Activity
import android.app.job.JobScheduler
import android.content.Intent
import android.media.MediaExtractor
import android.media.MediaFormat
import androidx.media3.common.util.UnstableApi
import androidx.media3.datasource.DataSourceInputStream
import androidx.media3.datasource.DataSpec
import androidx.media3.datasource.DefaultDataSource
import androidx.test.platform.app.InstrumentationRegistry
import java.io.File
import java.nio.ByteBuffer
import kotlinx.coroutines.MainScope
import kotlinx.coroutines.cancel
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import org.junit.After
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test

/** This module's own test app. The tests sign in, sign out and delete, so they run nowhere else. */
private const val TEST_APP = "io.github.hkvk.unabridged.audible.test"

/** Goes through Android's own job scheduler, which finds the account with [Audible.get]. */
@UnstableApi
class DownloadTest {
    private val phone = InstrumentationRegistry.getInstrumentation()
    private val context = phone.targetContext.also { check(it.packageName == TEST_APP) { "not in ${it.packageName}" } }
    private val folder = File(context.cacheDir, "download-test").apply { deleteRecursively() }
    private val secrets = File(folder, "secrets").apply { mkdirs() }
    private val fake = FakeAudible()
    private var scope = MainScope()
    private lateinit var screen: Activity
    private lateinit var audible: Audible
    private lateinit var book: AudibleBook

    @Before
    fun signIn() = test {
        context.getSystemService(JobScheduler::class.java).cancelAll()
        screen = phone.startActivitySync(Intent(context, TestScreen::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
        val attempt = """{"store":"us","serial":"$SERIAL","verifier":"v"}"""
        SecretFile(File(secrets, "audible-sign-in")).save(attempt.toByteArray())
        start()
        audible.finishSignIn(REDIRECT).join()
        book = audible.library.books.first { it != null }!!.first { it.asin == HOBBIT }
    }

    @After
    fun signOut() = test {
        audible.signOut()
        scope.cancel()
        fake.close()
        screen.finish()
        folder.deleteRecursively()
    }

    /** The app as it starts, with whatever an earlier start left on the phone. */
    private fun start() {
        scope.cancel()
        scope = MainScope()
        audible = Audible(context, File(folder, "files"), secrets, scope)
        Audible.use(audible)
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

        start()
        assertTrue(reaches { it != null } is Download.Paused)
        audible.downloads.start(book)
        reaches { it is Download.Done }
        val playable = audible.playable(book)
        assertEquals(listOf("Opening Credits", "Chapter 1"), playable.chapters.map { it.title })
        assertEquals(3_205_481, playable.lengthMs)

        assertEquals("ftypM4B ", String(read(playable, 0), 4, 8))
        assertDecodes(audible.downloads.file(HOBBIT)!!)

        audible.downloads.delete(HOBBIT)
        assertFalse(HOBBIT in audible.downloads.all.value)
        assertEquals(null, audible.downloads.file(HOBBIT))
    }

    @Test
    fun aBookPlaysAsItArrivesAndIsTheSameOnceDownloaded() = test {
        audible.openStream(book)
        val playable = audible.playable(book)
        val streamed = read(playable, 0)
        assertEquals("ftypM4B ", String(streamed, 4, 8))
        assertArrayEquals(streamed.copyOfRange(5_000, streamed.size), read(playable, 5_000))

        audible.downloads.start(book)
        reaches { it is Download.Done }
        assertArrayEquals(audible.downloads.file(HOBBIT)!!.readBytes(), streamed)
        assertArrayEquals(streamed, read(playable, 0))
    }

    /** Everything from [position] on, the way a player reads it. */
    private fun read(playable: Playable, position: Long): ByteArray {
        val source = audible.dataSources(DefaultDataSource.Factory(context)).createDataSource()
        val spec = DataSpec.Builder().setUri(playable.uri).setPosition(position).build()
        return DataSourceInputStream(source, spec).use { it.readBytes() }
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
