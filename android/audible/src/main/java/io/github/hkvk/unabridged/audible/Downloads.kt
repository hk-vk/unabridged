package io.github.hkvk.unabridged.audible

import io.github.hkvk.unabridged.audible.bridge.DownloadProgress
import io.github.hkvk.unabridged.audible.bridge.DownloadStep
import io.github.hkvk.unabridged.audible.bridge.removeDownload
import java.io.File
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Semaphore
import kotlinx.coroutines.sync.withPermit
import kotlinx.coroutines.withContext

private const val AT_ONCE = 2

/**
 * Books on the phone and on their way to it. Android runs the downloads as
 * jobs, so they go on when the app is closed.
 */
class Downloads internal constructor(private val jobs: DownloadJobs, private val scope: CoroutineScope) {
    private val _all = MutableStateFlow<Map<String, Download>>(emptyMap())
    private val wanted = MutableStateFlow<Map<String, Wanted>>(emptyMap())
    private val running = MutableStateFlow<Set<String>>(emptySet())
    private val slots = Semaphore(AT_ONCE)

    /** Runs one write at a time, so an older list never lands on a newer one. */
    private val disk = Dispatchers.IO.limitedParallelism(1)

    @Volatile
    private var shelf: Shelf? = null

    /** By ASIN. */
    val all: StateFlow<Map<String, Download>> = _all.asStateFlow()

    internal suspend fun open(shelf: Shelf) = withContext(disk) {
        val saved = shelf.downloads.read().orEmpty()
        val files = shelf.books.listFiles().orEmpty().toList()
        val done = files.filter { it.extension == "m4b" }.associate { it.nameWithoutExtension to Download.Done(it.length()) }
        wanted.value = saved - done.keys
        _all.value = done + wanted.value.mapValues { (asin, book) ->
            if (jobs.isScheduled(asin)) Download.Waiting else Download.Paused(fractionOf(asin, book, files), book.problem)
        }
        this@Downloads.shelf = shelf
    }

    /** Stops everything and keeps the files, for when this account signs in again. */
    internal fun close() {
        shelf = null
        wanted.value.keys.forEach(jobs::cancel)
        wanted.value = emptyMap()
        _all.value = emptyMap()
    }

    /** Downloads [book], or goes on where it stopped. Call it for a tap, while the app shows. */
    fun start(book: AudibleBook, wifiOnly: Boolean = false) {
        val asin = book.asin
        if (shelf == null || _all.value[asin].let { it != null && it !is Download.Paused }) return
        val total = wanted.value[asin]?.totalBytes ?: 0
        remember { it + (asin to Wanted(book.title, total)) }
        set(asin, Download.Waiting)
        if (!jobs.schedule(book, wifiOnly)) pause(asin, Problem.Other)
    }

    fun pause(asin: String) {
        if (asin !in wanted.value) return
        pause(asin, null)
        jobs.cancel(asin)
    }

    /** Takes the book off the phone, finished or not. */
    suspend fun delete(asin: String) {
        val shelf = shelf ?: return
        remember { it - asin }
        jobs.cancel(asin)
        running.first { asin !in it }
        bridged { removeDownload(shelf.books.path, asin) }
        _all.update { it - asin }
    }

    /** The finished book, if it is on the phone. */
    internal fun file(asin: String): File? = shelf?.file(asin)?.takeIf(File::exists)

    /** Does the work, for the job that asked. True when it is worth trying again later. */
    internal suspend fun run(asin: String): Boolean {
        val shelf = shelf ?: return false
        if (asin !in wanted.value) return false
        // One stopped a moment ago may still be letting go of the same file.
        running.first { asin !in it }
        running.update { it + asin }
        try {
            return slots.withPermit { download(shelf, asin) }
        } finally {
            running.update { it - asin }
        }
    }

    /** Android stopped the job. True when it should start it again. */
    internal fun stopped(asin: String, byListener: Boolean): Boolean {
        if (_all.value[asin].let { it == null || it is Download.Paused || it is Download.Done }) return false
        if (byListener) pause(asin, null) else set(asin, Download.Waiting)
        return !byListener
    }

    private suspend fun download(shelf: Shelf, asin: String): Boolean {
        set(asin, Download.Running(fractionOf(_all.value[asin])))
        try {
            val room = withContext(Dispatchers.IO) {
                shelf.books.mkdirs()
                shelf.books.usableSpace.toULong()
            }
            val contents = bridged { shelf.account.download(asin, shelf.books.path, room, Progress(asin)) }
            withContext(Dispatchers.IO) { shelf.keep(asin, contents) }
        } catch (error: AudibleException) {
            // The book can be whole even so, when only its chapters didn't come.
            if (!shelf.file(asin).exists()) {
                if (error.problem != Problem.Offline) pause(asin, error.problem) else set(asin, Download.Waiting)
                return error.problem == Problem.Offline
            }
        }
        remember { it - asin }
        set(asin, Download.Done(shelf.file(asin).length()))
        return false
    }

    private inner class Progress(private val asin: String) : DownloadProgress {
        override fun moved(step: DownloadStep, done: ULong, total: ULong) {
            val fraction = if (total == 0uL) 0f else (done.toDouble() / total.toDouble()).toFloat()
            if (step == DownloadStep.DOWNLOADING && wanted.value[asin]?.totalBytes != total.toLong()) {
                remember { all -> all[asin]?.let { all + (asin to it.copy(totalBytes = total.toLong())) } ?: all }
            }
            _all.update { all ->
                // A pause may already have come in between.
                if (all[asin] !is Download.Running && all[asin] !is Download.Preparing) return@update all
                all + (asin to if (step == DownloadStep.DOWNLOADING) Download.Running(fraction) else Download.Preparing(fraction))
            }
        }
    }

    private fun pause(asin: String, problem: Problem?) {
        remember { all -> all[asin]?.let { all + (asin to it.copy(problem = problem)) } ?: all }
        set(asin, Download.Paused(fractionOf(_all.value[asin]), problem))
    }

    private fun set(asin: String, download: Download) = _all.update { it + (asin to download) }

    private fun remember(edit: (Map<String, Wanted>) -> Map<String, Wanted>) {
        wanted.update(edit)
        val shelf = shelf ?: return
        scope.launch(disk) { if (this@Downloads.shelf === shelf) shelf.downloads.write(wanted.value) }
    }
}

private fun fractionOf(download: Download?): Float = when (download) {
    is Download.Running -> download.fraction
    is Download.Preparing -> 1f
    is Download.Paused -> download.fraction
    is Download.Waiting, is Download.Done, null -> 0f
}

/** How much of the file is there after the app was closed. */
private fun fractionOf(asin: String, book: Wanted, files: List<File>): Float {
    val have = files.filter { it.name.startsWith("$asin.") }.maxOfOrNull(File::length) ?: 0
    return if (book.totalBytes <= 0) 0f else (have.toFloat() / book.totalBytes).coerceIn(0f, 1f)
}
