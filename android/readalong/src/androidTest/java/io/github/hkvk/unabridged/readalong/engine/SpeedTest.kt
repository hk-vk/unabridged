package io.github.hkvk.unabridged.readalong.engine

import android.app.Instrumentation
import android.app.KeyguardManager
import android.net.Uri
import android.os.BatteryManager
import android.os.Build
import android.os.Bundle
import android.os.PowerManager
import android.os.Process
import android.os.SystemClock
import android.util.Log
import androidx.media3.datasource.DefaultDataSource
import androidx.media3.extractor.DefaultExtractorsFactory
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import java.io.File
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Test
import org.junit.runner.RunWith

/**
 * Measures one model on one clip. It runs only when given both; README.md has the commands. Each model needs a run of
 * its own, since the peak memory it reports is the process's. What it finds is printed by `am instrument` and added to
 * files/speed.txt.
 */
@RunWith(AndroidJUnit4::class)
class SpeedTest {
    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val arguments = InstrumentationRegistry.getArguments()
    private val context = instrumentation.targetContext
    private val power = context.getSystemService(PowerManager::class.java)

    @Test
    fun measure() {
        val model = arguments.getString("model")
        val clip = arguments.getString("clip")
        assumeTrue("Needs a model and a clip", model != null && clip != null)
        KeepRunning.during(context) { measure(readable(model!!), readable(clip!!)) }
    }

    private fun measure(model: File, clip: File) {
        val threads = arguments.getString("threads")?.toInt() ?: 4
        val kernels = arguments.getString("kernels")?.let(Kernels::valueOf) ?: Kernels.best()
        val rounds = arguments.getString("rounds")?.toInt() ?: 1
        val before = memory("VmHWM")
        report("== ${model.name}, $kernels, $threads threads, ${Build.MODEL}")
        reportPhone("before")

        val opening = SystemClock.elapsedRealtime()
        (if (model.extension == "tzf") PackTranscriber.open(model, threads) else ModelTranscriber.open(model, threads, kernels)).use { transcriber ->
            report("opened in ${SystemClock.elapsedRealtime() - opening} ms")
            AudioReader(DefaultExtractorsFactory(), DefaultDataSource.Factory(context), Uri.fromFile(clip)).use { audio ->
                val measured = mutableListOf<Measured>()
                repeat(rounds) {
                    var from = 0L
                    do {
                        measured += transcribe(transcriber, audio, from)
                        from += PIECE_MS
                    } while (measured.last().audioMs >= PIECE_MS)
                }
                report(measured.filter { it.audioMs > 0 }, before)
            }
        }
    }

    private class Measured(val audioMs: Long, val decodeMs: Long, val workMs: Long, val cpuMs: Long, val heard: Transcript)

    private fun transcribe(transcriber: Transcriber, audio: AudioReader, from: Long): Measured {
        val decoding = SystemClock.elapsedRealtime()
        val samples = audio.read(from, from + PIECE_MS)
        val working = SystemClock.elapsedRealtime()
        val cpu = Process.getElapsedCpuTime()
        val heard = if (samples.isEmpty()) Transcript(emptyList(), emptyList()) else runBlocking {
            transcriber.transcribe(samples, SpokenLanguage.English)
        }
        return Measured(
            audioMs = samples.size * 1000L / SPEECH_RATE,
            decodeMs = working - decoding,
            workMs = SystemClock.elapsedRealtime() - working,
            cpuMs = Process.getElapsedCpuTime() - cpu,
            heard = heard,
        )
    }

    private fun report(pieces: List<Measured>, memoryBefore: Long) {
        val audio = pieces.sumOf { it.audioMs }
        val decode = pieces.sumOf { it.decodeMs }
        val work = pieces.sumOf { it.workMs }
        report("speed %.1f seconds of audio per second, decoding the file included".format(audio.toDouble() / (work + decode)))
        report("audio $audio ms, decoding $decode ms, transcribing $work ms, processor ${pieces.sumOf { it.cpuMs }} ms")
        report("each piece: ${pieces.joinToString(" ") { it.workMs.toString() }} ms")
        report("peak memory ${memory("VmHWM") / 1024} MB (${memoryBefore / 1024} before), of it now not a mapped file ${memory("RssAnon") / 1024} MB")
        reportPhone("after")

        val words = pieces.flatMap { it.heard.words }
        val first = pieces.first().heard
        val timed = words.isNotEmpty() && pieces.all { inOrder(it) }
        report("word times ${if (timed) "yes" else "no"}, ${words.size} words, ${pieces.sumOf { it.heard.lines.size }} lines")
        report("starts: " + first.words.ifEmpty { first.lines }.take(8).joinToString(" ") { "${it.text}@${it.startMs}" })
        assertTrue("Heard nothing", pieces.any { it.heard.lines.isNotEmpty() || it.heard.words.isNotEmpty() })
    }

    /** Whatever can make the same work take longer. */
    private fun reportPhone(moment: String) {
        val screen = if (power.isInteractive) "on" else "off"
        val locked = context.getSystemService(KeyguardManager::class.java).isKeyguardLocked
        val charging = context.getSystemService(BatteryManager::class.java).isCharging
        val heat = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) power.currentThermalStatus else -1
        report(
            "$moment: screen $screen, locked $locked, charging $charging, battery saver ${power.isPowerSaveMode}, " +
                "heat $heat (0 is cool), allowed on cores ${status("Cpus_allowed_list")}",
        )
    }

    private fun inOrder(piece: Measured): Boolean {
        val starts = piece.heard.words.map { it.startMs }
        return starts == starts.sorted() && starts.distinct().size > starts.size / 2 && starts.all { it in 0..piece.audioMs }
    }

    private fun readable(path: String) = File(path).also { assertTrue("Can't read $path", it.canRead()) }

    private fun memory(name: String): Long = status(name).filter(Char::isDigit).toLong()

    private fun status(name: String): String = File("/proc/self/status").useLines { lines ->
        lines.first { it.startsWith("$name:") }.substringAfter(':').trim()
    }

    private fun report(line: String) {
        Log.i("ReadAlongSpeed", line)
        File(context.filesDir, "speed.txt").appendText(line + "\n")
        instrumentation.sendStatus(0, Bundle().apply { putString(Instrumentation.REPORT_KEY_STREAMRESULT, "\n$line") })
    }

    private companion object {
        const val PIECE_MS = 30_000L
    }
}
