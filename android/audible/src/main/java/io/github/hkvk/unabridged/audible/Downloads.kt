package io.github.hkvk.unabridged.audible

import android.content.Context
import android.os.storage.StorageManager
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
private val NEEDED_BYTES = Regex("""(\d+)\s+bytes needed""")

internal interface StorageRoom {
    fun usableBytes(directory: File): Long
    fun reclaim(directory: File, neededBytes: Long?)
}

internal class AndroidStorageRoom(private val context: Context) : StorageRoom {
    override fun usableBytes(directory: File): Long {
        directory.mkdirs()
        return directory.usableSpace.coerceAtLeast(0L)
    }

    override fun reclaim(directory: File, neededBytes: Long?) {
        runCatching {
            directory.mkdirs()
            val storage = context.getSystemService(StorageManager::class.java) ?: return
            val uuid = storage.getUuidForPath(directory)
            val allocatable = storage.getAllocatableBytes(uuid)
            val target = neededBytes ?: return
            if (target in 1..allocatable) {
                storage.allocateBytes(uuid, target)
            }
        }
    }
}

internal fun parseNeededBytes(message: String?): Long? =
    message?.let { NEEDED_BYTES.find(it)?.groupValues?.get(1)?.toLongOrNull() }

/**
 * Books on the phone and on their way to it. Android runs the downloads as
 * jobs, so they go on when the app is closed.
 */
class Downloads internal constructor(
    private val jobs: DownloadJobs,
    private val scope: CoroutineScope,
    private val storage: StorageRoom = object : StorageRoom {
        override fun usableBytes(directory: File): Long {
            directory.mkdirs()
            return directory.usableSpace.coerceAtLeast(0L)
        }

        override fun reclaim(directory: File, neededBytes: Long?) = Unit
    },
) {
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
            val fetched = files.filter { it.name.startsWith("$asin.") }.maxOfOrNull(File::length) ?: 0
            book.restored(fetched, jobs.isScheduled(asin))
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

    /** Whether downloads wait for a network that isn't paid by the megabyte. Set it before anything starts. */
    @Volatile
    var wifiOnly = false

    /** For downloads that begin from now on. */
    @Volatile
    var quality = SoundQuality.High

    /** Moves the downloads of [books] that aren't done over to [wifiOnly] as it is now. */
    fun reschedule(books: List<AudibleBook>) = books
        .filter { book -> _all.value[book.asin].let { it is Download.Waiting || it is Download.Running } }
        .forEach {
            pause(it.asin)
            start(it)
        }

    /** Downloads [book], or goes on where it stopped. Call it for a tap, while the app shows. */
    fun start(book: AudibleBook) {
        val asin = book.asin
        if (shelf == null || _all.value[asin].let { it != null && it !is Download.Paused }) return
        val before = wanted.value[asin]
        val now = Wanted(book.title, before?.totalBytes ?: 0, quality = before?.quality ?: quality)
        remember { it + (asin to now) }
        wait(asin)
        if (!jobs.schedule(book, now.quality, wifiOnly)) pause(asin, Problem.Other)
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
        val quality = wanted.value[asin]?.quality ?: return false
        // One stopped a moment ago may still be letting go of the same file.
        running.first { asin !in it }
        running.update { it + asin }
        try {
            return slots.withPermit { download(shelf, asin, quality) }
        } finally {
            running.update { it - asin }
        }
    }

    /** Android stopped the job. True when it should start it again. */
    internal fun stopped(asin: String, byListener: Boolean): Boolean {
        if (_all.value[asin].let { it == null || it is Download.Paused || it is Download.Done }) return false
        if (byListener) pause(asin, null) else wait(asin)
        return !byListener
    }

    private suspend fun download(shelf: Shelf, asin: String, quality: SoundQuality): Boolean {
        set(asin, Download.Running(fractionOf(_all.value[asin])))
        try {
            val room = withContext(Dispatchers.IO) { storage.usableBytes(shelf.books).toULong() }
            val contents = try {
                bridged { shelf.account.download(asin, quality.bridge, shelf.books.path, room, Progress(asin)) }
            } catch (error: AudibleException) {
                if (error.problem != Problem.NoSpace) throw error
                // Free idle stream caches and ask Android to purge clearable caches before giving up.
                shelf.streams.evictIdle()
                val reclaimed = withContext(Dispatchers.IO) {
                    storage.reclaim(shelf.books, parseNeededBytes(error.message))
                    storage.usableBytes(shelf.books).toULong()
                }
                if (reclaimed <= room) throw error
                bridged { shelf.account.download(asin, quality.bridge, shelf.books.path, reclaimed, Progress(asin)) }
            }
            withContext(Dispatchers.IO) { shelf.keep(asin, contents) }
        } catch (error: AudibleException) {
            // The book can be whole even so, when only its chapters didn't come.
            if (!shelf.file(asin).exists()) return failed(asin, error.problem)
        }
        shelf.streams.forget(asin)
        remember { it - asin }
        set(asin, Download.Done(shelf.file(asin).length()))
        return false
    }

    /** True when it is worth trying again later. */
    private fun failed(asin: String, problem: Problem): Boolean {
        val book = wanted.value[asin]
        // A pause may have come just before.
        if (book == null || _all.value[asin] is Download.Paused) return false
        val again = book.toTryAgain(problem)
        if (again == null) {
            pause(asin, problem)
            return false
        }
        if (again != book) remember { it + (asin to again) }
        wait(asin)
        return true
    }

    private inner class Progress(private val asin: String) : DownloadProgress {
        override fun moved(step: DownloadStep, done: ULong, total: ULong) {
            val fraction = if (total == 0uL) 0f else (done.toDouble() / total.toDouble()).toFloat()
            if (step == DownloadStep.DOWNLOADING) {
                val book = wanted.value[asin] ?: return
                fun moving(book: Wanted) = book.copy(totalBytes = total.toLong(), busyTries = 0)
                if (moving(book) != book) remember { all -> all[asin]?.let { all + (asin to moving(it)) } ?: all }
            }
            _all.update { all ->
                // A pause may already have come in between.
                if (all[asin] !is Download.Running && all[asin] !is Download.Preparing) return@update all
                all + (asin to if (step == DownloadStep.DOWNLOADING) Download.Running(fraction) else Download.Preparing(fraction))
            }
        }
    }

    private fun wait(asin: String) = set(asin, Download.Waiting(fractionOf(_all.value[asin])))

    private fun pause(asin: String, problem: Problem?) {
        remember { all -> all[asin]?.let { all + (asin to it.copy(problem = problem, busyTries = 0)) } ?: all }
        set(asin, Download.Paused(fractionOf(_all.value[asin]), problem))
    }

    private fun set(asin: String, download: Download) = _all.update { it + (asin to download) }

    private fun remember(edit: (Map<String, Wanted>) -> Map<String, Wanted>) {
        wanted.update(edit)
        val shelf = shelf ?: return
        scope.launch(disk) { if (this@Downloads.shelf === shelf) shelf.downloads.write(wanted.value) }
    }
}
