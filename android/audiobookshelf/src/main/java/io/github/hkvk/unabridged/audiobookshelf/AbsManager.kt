package io.github.hkvk.unabridged.audiobookshelf

import android.content.Context
import android.net.ConnectivityManager
import android.net.NetworkCapabilities
import android.os.Build
import io.github.hkvk.unabridged.audiobookshelf.bridge.AbsBookmark
import io.github.hkvk.unabridged.audiobookshelf.bridge.AbsClient
import io.github.hkvk.unabridged.audiobookshelf.bridge.AbsDownloadProgress
import io.github.hkvk.unabridged.audiobookshelf.bridge.AbsException
import io.github.hkvk.unabridged.audiobookshelf.bridge.AbsItem
import io.github.hkvk.unabridged.audiobookshelf.bridge.AbsMediaProgress
import io.github.hkvk.unabridged.audiobookshelf.bridge.AbsPlaySession
import io.github.hkvk.unabridged.audiobookshelf.bridge.AbsServerStatus
import io.github.hkvk.unabridged.audiobookshelf.bridge.AbsSessionLocal
import io.github.hkvk.unabridged.audiobookshelf.bridge.isSameServerOrigin
import io.github.hkvk.unabridged.audiobookshelf.bridge.probeServer
import io.github.hkvk.unabridged.audiobookshelf.bridge.restoreAbsClient
import io.github.hkvk.unabridged.audiobookshelf.bridge.signInAbs
import java.io.File
import java.util.UUID
import java.util.concurrent.ConcurrentHashMap
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.flow.updateAndGet
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Semaphore
import kotlinx.coroutines.sync.withPermit
import kotlinx.coroutines.withContext
import kotlinx.serialization.encodeToString
import kotlinx.serialization.json.Json

private const val SECRET_FILENAME = "audiobookshelf.secret"
private const val QUEUE_FILENAME = "abs_offline_sessions.json"
private const val BOOKS_CACHE_FILENAME = "abs_books_cache.json"
private const val BOOKMARKS_CACHE_FILENAME = "abs_bookmarks_cache.json"
private const val DOWNLOAD_DIR = "abs_downloads"
private const val MAX_OFFLINE_QUEUE = 100

/**
 * Coordinates the Audiobookshelf client, encrypted token vault, library list,
 * downloads, streaming sessions, bookmarks, and offline listening queue.
 */
class AbsManager(
    private val context: Context,
    private val scope: CoroutineScope,
    private val wifiOnlyDownloads: () -> Boolean = { true },
) {
    private val json = Json { ignoreUnknownKeys = true }
    private val secretFile = AbsSecretFile(File(context.noBackupFilesDir, SECRET_FILENAME))
    private val queueFile = File(context.filesDir, QUEUE_FILENAME)
    private val booksCacheFile = File(context.filesDir, BOOKS_CACHE_FILENAME)
    private val bookmarksCacheFile = File(context.filesDir, BOOKMARKS_CACHE_FILENAME)
    private val queueLock = Any()
    private val cacheLock = Any()
    private val downloadsRoot = File(context.filesDir, DOWNLOAD_DIR)

    @Volatile
    private var client: AbsClient? = null

    private val _account = MutableStateFlow<AbsAccount>(AbsAccount.SignedOut)
    val account: StateFlow<AbsAccount> = _account.asStateFlow()

    private val _books = MutableStateFlow<List<AbsBook>?>(null)
    val books: StateFlow<List<AbsBook>?> = _books.asStateFlow()

    private val _refreshing = MutableStateFlow(false)
    val refreshing: StateFlow<Boolean> = _refreshing.asStateFlow()

    private val _downloads = MutableStateFlow<Map<String, AbsDownload>>(emptyMap())
    val downloads: StateFlow<Map<String, AbsDownload>> = _downloads.asStateFlow()

    private val _bookmarks = MutableStateFlow<Map<String, List<AbsBookmark>>>(emptyMap())
    val bookmarks: StateFlow<Map<String, List<AbsBookmark>>> = _bookmarks.asStateFlow()

    private val _notice = MutableStateFlow<String?>(null)
    val notice: StateFlow<String?> = _notice.asStateFlow()

    private val downloadJobs = ConcurrentHashMap<String, Job>()

    init {
        scope.launch(Dispatchers.IO) {
            restore()
        }
    }

    fun showNotice(message: String) {
        _notice.value = message
    }

    fun clearNotice() {
        _notice.value = null
    }

    private fun restore() {
        val restored = try {
            restoreAbsClient(secretFile)
        } catch (_: AbsException) {
            null
        } ?: return
        client = restored
        val url = restored.serverUrl()
        _account.value = AbsAccount.Connected(
            serverUrl = url,
            host = serverHostKey(url),
            username = restored.username(),
            isHttp = restored.isHttp(),
        )
        loadBooksCache(url)?.let { cached -> _books.value = cached }
        loadBookmarksCache()?.let { cached -> _bookmarks.value = cached }
        scanExistingDownloads()
        refresh()
    }

    /** Returns true iff [url] targets the configured plain-`http://` server origin. */
    fun isAllowedCleartextUrl(url: String): Boolean {
        val current = client ?: return false
        return current.isHttp() && isSameServerOrigin(current.serverUrl(), url)
    }

    /** Returns the Authorization header if [url] matches the exact server origin. */
    fun authHeaderFor(url: String): Pair<String, String>? {
        val current = client ?: return null
        if (!isSameServerOrigin(current.serverUrl(), url)) return null
        return "Authorization" to "Bearer ${current.accessToken()}"
    }

    /** Refreshes the exact [failedToken] synchronously when Media3 hits HTTP 401. */
    fun refreshAuthHeaderFor(url: String, failedToken: String): Pair<String, String>? {
        val current = client ?: return null
        if (!isSameServerOrigin(current.serverUrl(), url)) return null
        return try {
            val token = kotlinx.coroutines.runBlocking { current.refreshAuth(failedToken) }
            "Authorization" to "Bearer $token"
        } catch (_: AbsException) {
            null
        }
    }

    /** Probes an address before asking for credentials. */
    suspend fun probe(address: String): AbsServerStatus = withContext(Dispatchers.IO) {
        probeServer(address)
    }

    /** Signs in and starts fetching libraries and books. */
    suspend fun signIn(address: String, username: String, password: String) = withContext(Dispatchers.IO) {
        val signedIn = signInAbs(address, username, password, secretFile)
        client = signedIn
        val url = signedIn.serverUrl()
        _account.value = AbsAccount.Connected(
            serverUrl = url,
            host = serverHostKey(url),
            username = signedIn.username(),
            isHttp = signedIn.isHttp(),
        )
        scanExistingDownloads()
        refreshNow()
    }

    /** Refreshes libraries, items, user progress, and flushes any offline sessions. */
    fun refresh() {
        if (client == null || _refreshing.value) return
        scope.launch(Dispatchers.IO) { refreshNow() }
    }

    private suspend fun refreshNow() {
        val active = client ?: return
        _refreshing.value = true
        try {
            flushOfflineSessions(active)
            val previousById = _books.value.orEmpty().associateBy { it.itemId }

            val (libs, state) = coroutineScope {
                val libsDeferred = async { active.libraries() }
                val stateDeferred = async { active.userState() }
                libsDeferred.await() to stateDeferred.await()
            }
            val progressById = state.progress.associateBy { it.itemId }
            val bookmarksByItem = state.bookmarks.groupBy { it.itemId }
            _bookmarks.value = bookmarksByItem
            saveBookmarksCache(bookmarksByItem)

            val rawItems = coroutineScope {
                libs.map { lib -> async { active.items(lib.id) } }.awaitAll().flatten()
            }

            // Expand items that actually have missing chapters (and weren't already checked
            // at the same updatedAtMs) with bounded concurrency.
            val semaphore = Semaphore(6)
            val expandedById = coroutineScope {
                rawItems.mapNotNull { raw ->
                    val prev = previousById[raw.id]
                    val skip = raw.chapters.isNotEmpty() ||
                        raw.numChapters == 0u ||
                        (prev != null && prev.updatedAt == raw.updatedAtMs && prev.chaptersChecked)
                    if (skip) null
                    else async {
                        semaphore.withPermit {
                            raw.id to runCatching { active.item(raw.id) }.getOrNull()
                        }
                    }
                }.awaitAll().mapNotNull { (id, full) -> full?.let { id to it } }.toMap()
            }

            val serverUrl = active.serverUrl()
            val allItems = rawItems.map { raw ->
                val full = expandedById[raw.id]
                val prev = previousById[raw.id]
                val p = progressById[raw.id]
                if (full != null) {
                    full.toAbsBook(serverUrl, p, expanded = true)
                } else {
                    val base = raw.toAbsBook(serverUrl, p, expanded = false)
                    if (prev != null && prev.updatedAt == base.updatedAt && prev.chaptersChecked) {
                        base.copy(
                            chapters = base.chapters.ifEmpty { prev.chapters },
                            chaptersChecked = true,
                            audioCodec = base.audioCodec ?: prev.audioCodec,
                            audioBitRate = base.audioBitRate ?: prev.audioBitRate,
                            audioFormat = base.audioFormat ?: prev.audioFormat,
                        )
                    } else {
                        base
                    }
                }
            }
            _books.value = allItems
            saveBooksCache(allItems)
            _account.update { acc ->
                if (acc is AbsAccount.Connected) acc.copy(offline = false) else acc
            }
        } catch (_: AbsException.Offline) {
            _account.update { acc ->
                if (acc is AbsAccount.Connected) acc.copy(offline = true) else acc
            }
        } catch (_: AbsException) {
            // Keep cached books visible if a refresh fails temporarily.
        } finally {
            _refreshing.value = false
        }
    }

    /** Lightweight single-item remote progress check via `GET /api/me/progress/:id`. */
    suspend fun itemProgress(itemId: String): AbsMediaProgress? = withContext(Dispatchers.IO) {
        val active = client ?: return@withContext null
        try {
            active.itemProgress(itemId)
        } catch (_: AbsException) {
            null
        }
    }

    /** Downloads cover bytes for a book on the connected server. */
    suspend fun cover(itemId: String, width: Int = 600): ByteArray? = withContext(Dispatchers.IO) {
        val active = client ?: return@withContext null
        try {
            active.cover(itemId, width.toUInt())
        } catch (_: AbsException) {
            null
        }
    }

    /** Sanitizes a server `itemId` for safe use as a single local path segment. */
    private fun safeItemKey(itemId: String): String =
        itemId.replace('/', '_').replace('\\', '_').replace("..", "_")

    /** Downloads and caches the cover for [itemId], refreshing if server metadata updated. */
    suspend fun coverFile(itemId: String, width: Int = 600): File? = withContext(Dispatchers.IO) {
        val dir = File(context.cacheDir, "abs_covers").apply { mkdirs() }
        val file = File(dir, "${safeItemKey(itemId)}.jpg")
        val updatedAt = _books.value?.find { it.itemId == itemId }?.updatedAt ?: 0L
        if (file.isFile && file.length() > 0L && updatedAt <= file.lastModified() + 5_000L) {
            return@withContext file
        }
        val bytes = cover(itemId, width) ?: return@withContext file.takeIf { it.isFile && it.length() > 0L }
        if (bytes.isEmpty()) return@withContext null
        runCatching {
            val tmp = File("${file.path}.tmp.${UUID.randomUUID()}")
            tmp.writeBytes(bytes)
            if (!tmp.renameTo(file)) {
                tmp.delete()
            }
            file
        }.getOrNull()
    }

    /** Starts a streaming session for [itemId]. */
    suspend fun startPlay(itemId: String): AbsPlaySession = withContext(Dispatchers.IO) {
        val active = client ?: throw AbsException.Unauthorized("sign in to Audiobookshelf first")
        val device = "${Build.MANUFACTURER} ${Build.MODEL}".trim()
        active.startPlay(itemId, device)
    }

    /** Syncs playback position for an active streaming session, falling back on 404 or queuing offline if unreachable. */
    fun syncSession(
        itemId: String,
        sessionId: String,
        currentTimeMs: Long,
        startTimeMs: Long,
        timeListenedSecs: Long,
        durationMs: Long,
        startedAtMs: Long,
        onSessionExpired: () -> Unit = {},
    ) {
        val active = client ?: return
        scope.launch(Dispatchers.IO) {
            try {
                active.syncSession(
                    sessionId,
                    currentTimeMs.coerceAtLeast(0L).toULong(),
                    timeListenedSecs.coerceAtLeast(0L).toULong(),
                    durationMs.coerceAtLeast(0L).toULong(),
                )
            } catch (e: AbsException.Http) {
                if (e.status.toInt() == 404) {
                    onSessionExpired()
                    try {
                        active.setProgress(
                            itemId,
                            currentTimeMs.coerceAtLeast(0L).toULong(),
                            durationMs.coerceAtLeast(0L).toULong(),
                            false,
                        )
                        return@launch
                    } catch (_: AbsException) {
                    }
                }
                enqueueSession(
                    QueuedLocalSession(
                        id = UUID.randomUUID().toString(),
                        itemId = itemId,
                        durationMs = durationMs,
                        currentTimeMs = currentTimeMs,
                        timeListenedSecs = timeListenedSecs,
                        startTimeMs = startTimeMs,
                        startedAtMs = startedAtMs,
                        updatedAtMs = System.currentTimeMillis(),
                    ),
                )
            } catch (_: AbsException) {
                enqueueSession(
                    QueuedLocalSession(
                        id = UUID.randomUUID().toString(),
                        itemId = itemId,
                        durationMs = durationMs,
                        currentTimeMs = currentTimeMs,
                        timeListenedSecs = timeListenedSecs,
                        startTimeMs = startTimeMs,
                        startedAtMs = startedAtMs,
                        updatedAtMs = System.currentTimeMillis(),
                    ),
                )
            }
        }
    }

    /** Closes an active streaming session with final position and elapsed time. */
    fun closeSession(sessionId: String, currentTimeMs: Long, timeListenedSecs: Long, durationMs: Long) {
        val active = client ?: return
        scope.launch(Dispatchers.IO) {
            try {
                active.closeSession(
                    sessionId,
                    currentTimeMs.coerceAtLeast(0L).toULong(),
                    timeListenedSecs.coerceAtLeast(0L).toULong(),
                    durationMs.coerceAtLeast(0L).toULong(),
                )
            } catch (_: AbsException) {
            }
        }
    }

    /** Records an offline listening session and sends it immediately if online, or queues it. */
    fun recordOfflineListening(
        itemId: String,
        durationMs: Long,
        startTimeMs: Long,
        currentTimeMs: Long,
        timeListenedSecs: Long,
        startedAtMs: Long,
    ) {
        val entry = QueuedLocalSession(
            id = UUID.randomUUID().toString(),
            itemId = itemId,
            durationMs = durationMs,
            currentTimeMs = currentTimeMs,
            timeListenedSecs = timeListenedSecs,
            startTimeMs = startTimeMs,
            startedAtMs = startedAtMs,
            updatedAtMs = System.currentTimeMillis(),
        )
        scope.launch(Dispatchers.IO) {
            val active = client
            if (active != null) {
                try {
                    active.reportLocalSession(entry.toBridge())
                    return@launch
                } catch (_: AbsException) {
                }
            }
            enqueueSession(entry)
        }
    }

    /** Updates progress directly via `PATCH /api/me/progress/:id` (used when user chooses "Stay here"). */
    fun setProgress(itemId: String, positionMs: Long, durationMs: Long) {
        val active = client ?: return
        val updatedBooks = _books.updateAndGet { list ->
            list?.map {
                if (it.itemId == itemId) it.copy(positionMs = positionMs, progressUpdatedAt = System.currentTimeMillis())
                else it
            }
        }
        scope.launch(Dispatchers.IO) {
            updatedBooks?.let(::saveBooksCache)
            try {
                active.setProgress(itemId, positionMs.coerceAtLeast(0L).toULong(), durationMs.coerceAtLeast(0L).toULong(), false)
            } catch (_: AbsException) {
            }
        }
    }

    /** Marks a book finished or not on the server. */
    fun setFinished(itemId: String, positionMs: Long, durationMs: Long, finished: Boolean) {
        val active = client ?: return
        val updatedBooks = _books.updateAndGet { list ->
            list?.map {
                if (it.itemId == itemId) {
                    it.copy(
                        finished = finished,
                        positionMs = if (finished) 0L else positionMs,
                        progressUpdatedAt = System.currentTimeMillis(),
                    )
                } else it
            }
        }
        scope.launch(Dispatchers.IO) {
            updatedBooks?.let(::saveBooksCache)
            try {
                active.setProgress(itemId, positionMs.coerceAtLeast(0L).toULong(), durationMs.coerceAtLeast(0L).toULong(), finished)
            } catch (_: AbsException) {
                if (finished) {
                    enqueueSession(
                        QueuedLocalSession(
                            id = UUID.randomUUID().toString(),
                            itemId = itemId,
                            durationMs = durationMs,
                            currentTimeMs = durationMs,
                            timeListenedSecs = 0L,
                            startTimeMs = positionMs,
                            startedAtMs = System.currentTimeMillis(),
                            updatedAtMs = System.currentTimeMillis(),
                        ),
                    )
                }
            }
        }
    }

    /** Mirrors a new bookmark to the Audiobookshelf server (best-effort). */
    fun createBookmark(itemId: String, timeMs: Long, title: String) {
        val active = client ?: return
        scope.launch(Dispatchers.IO) {
            try {
                active.createBookmark(itemId, timeMs.coerceAtLeast(0L).toULong(), title)
            } catch (_: AbsException) {
            }
        }
    }

    /** Mirrors a bookmark deletion to the Audiobookshelf server (best-effort). */
    fun deleteBookmark(itemId: String, timeMs: Long) {
        val active = client ?: return
        scope.launch(Dispatchers.IO) {
            try {
                active.deleteBookmark(itemId, timeMs.coerceAtLeast(0L).toULong())
            } catch (_: AbsException) {
            }
        }
    }

    /** Downloads every audio file of [itemId], respecting Wi-Fi-only settings and streaming live progress. */
    fun download(itemId: String) {
        val active = client ?: return
        if (downloadJobs[itemId]?.isActive == true) return
        if (wifiOnlyDownloads() && !onUnmeteredNetwork()) {
            _downloads.update { it + (itemId to AbsDownload.Failed("Waiting for Wi-Fi")) }
            return
        }
        val job = scope.launch(Dispatchers.IO) {
            _downloads.update { it + (itemId to AbsDownload.Waiting) }
            try {
                val full = active.item(itemId)
                val files = full.audioFiles.sortedBy { it.index }
                if (files.isEmpty()) {
                    _downloads.update { it + (itemId to AbsDownload.Failed("Server returned no audio files.")) }
                    return@launch
                }
                val dir = File(downloadsRoot, safeItemKey(itemId)).apply { mkdirs() }
                val total = files.sumOf { it.sizeBytes.toLong() }.coerceAtLeast(1L)
                var doneBytes = 0L
                val savedParts = mutableListOf<AbsDownloadedPart>()
                for ((idx, audioFile) in files.withIndex()) {
                    val baseName = audioFile.filename
                        .ifEmpty { "part_%03d.audio".format(idx) }
                        .replace("/", "_")
                        .replace("\\", "_")
                    val safeName = "%03d_%s".format(idx, baseName)
                    val target = File(dir, safeName)
                    val baseDone = doneBytes
                    _downloads.update { it + (itemId to AbsDownload.Running(baseDone, total)) }
                    val progress = object : AbsDownloadProgress {
                        override fun onProgress(downloadedBytes: ULong, totalBytes: ULong) {
                            val current = baseDone + downloadedBytes.toLong()
                            val expected = maxOf(total, baseDone + totalBytes.toLong(), current)
                            _downloads.update { it + (itemId to AbsDownload.Running(current, expected)) }
                        }
                    }
                    val ev = active.downloadFileWithProgress(itemId, audioFile.ino, target.absolutePath, progress)
                    doneBytes += ev.downloadedBytes.toLong()
                    savedParts.add(
                        AbsDownloadedPart(
                            path = target.absolutePath,
                            durationMs = audioFile.durationMs.toLong(),
                            sizeBytes = ev.downloadedBytes.toLong(),
                        ),
                    )
                }
                val manifest = File(dir, "parts.json")
                val tmp = File(dir, "parts.json.tmp")
                tmp.writeText(json.encodeToString(savedParts))
                tmp.renameTo(manifest)
                if (full.chapters.isNotEmpty()) {
                    _books.update { list ->
                        list?.map { b ->
                            if (b.itemId == itemId) b.copy(chapters = full.chapters, chaptersChecked = true) else b
                        }
                    }
                }
                _downloads.update { it + (itemId to AbsDownload.Done(savedParts)) }
            } catch (_: CancellationException) {
                if (client != null) {
                    val running = _downloads.value[itemId] as? AbsDownload.Running
                    val frac = if (running != null && running.totalBytes > 0L) {
                        (running.downloadedBytes.toFloat() / running.totalBytes.toFloat()).coerceIn(0f, 1f)
                    } else 0f
                    _downloads.update { it + (itemId to AbsDownload.Paused(frac)) }
                }
            } catch (e: AbsException) {
                if (client != null) {
                    _downloads.update { it + (itemId to AbsDownload.Failed(e.message ?: "Download failed")) }
                }
            } finally {
                val thisJob = coroutineContext[Job]
                if (thisJob != null) {
                    downloadJobs.remove(itemId, thisJob)
                }
            }
        }
        downloadJobs[itemId] = job
    }

    /** Pauses an active download, keeping partial bytes for resume. Leaves job in map until settled so removeDownload joins cleanly. */
    fun pauseDownload(itemId: String) {
        downloadJobs[itemId]?.cancel()
    }

    /** Deletes downloaded files for [itemId], waiting for any active job to stop first so Paused can't race back. */
    fun removeDownload(itemId: String) {
        val job = downloadJobs.remove(itemId)
        job?.cancel()
        scope.launch(Dispatchers.IO) {
            job?.join()
            File(downloadsRoot, safeItemKey(itemId)).deleteRecursively()
            _downloads.update { it - itemId }
        }
    }

    /** Returns local downloaded parts for [itemId], if complete. */
    fun downloadedParts(itemId: String): List<AbsDownloadedPart>? = (_downloads.value[itemId] as? AbsDownload.Done)?.parts

    /** Signs out of Audiobookshelf without touching Audible or local files. */
    fun signOut() {
        val active = client
        client = null
        downloadJobs.values.forEach { it.cancel() }
        downloadJobs.clear()
        synchronized(queueLock) { saveQueueLocked(emptyList()) }
        clearCaches()
        _account.value = AbsAccount.SignedOut
        _books.value = null
        _bookmarks.value = emptyMap()
        _downloads.value = emptyMap()
        scope.launch(Dispatchers.IO) {
            try {
                active?.signOut()
            } catch (_: AbsException) {
            }
            secretFile.delete()
        }
    }

    private fun scanExistingDownloads() {
        val dirs = downloadsRoot.listFiles()?.filter { it.isDirectory } ?: return
        val found = mutableMapOf<String, AbsDownload>()
        for (dir in dirs) {
            val manifest = File(dir, "parts.json")
            if (manifest.isFile) {
                val parsed = runCatching { json.decodeFromString<List<AbsDownloadedPart>>(manifest.readText()) }.getOrNull()
                if (!parsed.isNullOrEmpty() && parsed.all { File(it.path).isFile }) {
                    found[dir.name] = AbsDownload.Done(parsed)
                    continue
                }
            }
            // Partial files without a completed parts.json manifest are resumable Paused downloads, never Done.
            val hasPartial = dir.listFiles()
                ?.any { it.isFile && it.length() > 0L && !it.name.endsWith(".json") && !it.name.endsWith(".tmp") }
                ?: false
            if (hasPartial) {
                found[dir.name] = AbsDownload.Paused(0f)
            }
        }
        if (found.isNotEmpty()) {
            _downloads.update { found + it }
        }
    }

    private fun onUnmeteredNetwork(): Boolean {
        val cm = context.getSystemService(ConnectivityManager::class.java) ?: return false
        val network = cm.activeNetwork ?: return false
        val caps = cm.getNetworkCapabilities(network) ?: return false
        return caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_NOT_METERED)
    }

    private fun loadBooksCache(expectedServerUrl: String): List<AbsBook>? = synchronized(cacheLock) {
        try {
            if (!booksCacheFile.isFile) return null
            val decoded = json.decodeFromString<List<CachedAbsBook>>(booksCacheFile.readText())
            decoded.map { it.toAbsBook() }.filter { it.serverUrl == expectedServerUrl }.takeIf { it.isNotEmpty() }
        } catch (_: Exception) {
            null
        }
    }

    private fun saveBooksCache(books: List<AbsBook>) = synchronized(cacheLock) {
        runCatching {
            val tmp = File("${booksCacheFile.path}.tmp.${UUID.randomUUID()}")
            tmp.writeText(json.encodeToString(books.map { it.toCached() }))
            if (!tmp.renameTo(booksCacheFile)) tmp.delete()
        }
    }

    private fun loadBookmarksCache(): Map<String, List<AbsBookmark>>? = synchronized(cacheLock) {
        try {
            if (!bookmarksCacheFile.isFile) return null
            val decoded = json.decodeFromString<List<CachedAbsBookmark>>(bookmarksCacheFile.readText())
            decoded.map { it.toBridge() }.groupBy { it.itemId }
        } catch (_: Exception) {
            null
        }
    }

    private fun saveBookmarksCache(bookmarksByItem: Map<String, List<AbsBookmark>>) = synchronized(cacheLock) {
        runCatching {
            val flat = bookmarksByItem.values.flatten().map { it.toCached() }
            if (flat.isEmpty()) {
                bookmarksCacheFile.delete()
                return@runCatching
            }
            val tmp = File("${bookmarksCacheFile.path}.tmp.${UUID.randomUUID()}")
            tmp.writeText(json.encodeToString(flat))
            if (!tmp.renameTo(bookmarksCacheFile)) tmp.delete()
        }
    }

    private fun clearCaches() = synchronized(cacheLock) {
        booksCacheFile.delete()
        bookmarksCacheFile.delete()
    }

    private fun loadQueueLocked(): List<QueuedLocalSession> = try {
        if (!queueFile.exists()) emptyList()
        else json.decodeFromString<List<QueuedLocalSession>>(queueFile.readText())
    } catch (_: Exception) {
        emptyList()
    }

    private fun saveQueueLocked(list: List<QueuedLocalSession>) {
        runCatching {
            if (list.isEmpty()) {
                queueFile.delete()
                return
            }
            val tmp = File(queueFile.path + ".tmp")
            tmp.writeText(json.encodeToString(list))
            tmp.renameTo(queueFile)
        }
    }

    private fun enqueueSession(entry: QueuedLocalSession) {
        synchronized(queueLock) {
            val queue = loadQueueLocked().toMutableList()
            val idx = queue.indexOfLast { it.itemId == entry.itemId }
            if (idx >= 0) {
                val existing = queue[idx]
                queue[idx] = existing.copy(
                    currentTimeMs = entry.currentTimeMs,
                    timeListenedSecs = existing.timeListenedSecs + entry.timeListenedSecs,
                    updatedAtMs = entry.updatedAtMs,
                    durationMs = if (entry.durationMs > 0L) entry.durationMs else existing.durationMs,
                )
            } else {
                queue.add(entry)
            }
            while (queue.size > MAX_OFFLINE_QUEUE) {
                queue.removeAt(0)
            }
            saveQueueLocked(queue)
        }
    }

    private suspend fun flushOfflineSessions(active: AbsClient) {
        val snapshot = synchronized(queueLock) { loadQueueLocked() }
        if (snapshot.isEmpty()) return
        // Track id -> flushed updatedAtMs so concurrently coalesced newer updates survive.
        val resolved = HashMap<String, Long>()
        for (entry in snapshot) {
            try {
                active.reportLocalSession(entry.toBridge())
                resolved[entry.id] = entry.updatedAtMs
            } catch (e: AbsException.Http) {
                val status = e.status.toInt()
                val permanentClientError = status in 400..499 && status != 401 && status != 408 && status != 429
                if (permanentClientError) resolved[entry.id] = entry.updatedAtMs
            } catch (_: AbsException) {
            }
        }
        if (resolved.isEmpty()) return
        synchronized(queueLock) {
            val current = loadQueueLocked().filter { entry ->
                val flushedAt = resolved[entry.id]
                flushedAt == null || entry.updatedAtMs > flushedAt
            }
            saveQueueLocked(current)
        }
    }

    private fun QueuedLocalSession.toBridge() = AbsSessionLocal(
        id = id,
        itemId = itemId,
        durationMs = durationMs.coerceAtLeast(0L).toULong(),
        currentTimeMs = currentTimeMs.coerceAtLeast(0L).toULong(),
        timeListenedSecs = timeListenedSecs.coerceAtLeast(0L).toULong(),
        startTimeMs = startTimeMs.coerceAtLeast(0L).toULong(),
        startedAtMs = startedAtMs,
        updatedAtMs = updatedAtMs,
    )

    private fun AbsItem.toAbsBook(serverUrl: String, p: AbsMediaProgress?, expanded: Boolean): AbsBook {
        val firstAudio = audioFiles.firstOrNull()
        return AbsBook(
            serverUrl = serverUrl,
            itemId = id,
            libraryId = libraryId,
            title = title,
            subtitle = subtitle,
            author = author,
            narrator = narrator,
            series = series,
            description = description,
            descriptionPlain = descriptionPlain,
            publishedYear = publishedYear,
            publishedDate = publishedDate,
            publisher = publisher,
            language = language,
            isbn = isbn,
            catalogAsin = asin,
            genres = genres,
            tags = tags,
            abridged = abridged,
            explicit = explicit,
            durationMs = durationMs.toLong(),
            addedAt = addedAtMs,
            updatedAt = updatedAtMs,
            sizeBytes = sizeBytes.toLong(),
            hasCover = hasCover,
            podcast = podcast,
            hasEbook = hasEbook,
            ebookFormat = ebookFormat,
            audioCodec = firstAudio?.codec,
            audioBitRate = firstAudio?.bitRate?.toInt(),
            audioFormat = cleanAudioFormat(firstAudio?.format),
            numAudioFiles = numAudioFiles?.toInt() ?: audioFiles.size.takeIf { it > 0 },
            chaptersChecked = expanded || chapters.isNotEmpty() || numChapters == 0u,
            chapters = chapters,
            positionMs = p?.positionMs?.toLong() ?: 0L,
            finished = p?.finished ?: false,
            progressUpdatedAt = p?.updatedAtMs ?: 0L,
        )
    }

    private fun cleanAudioFormat(raw: String?): String? {
        val t = raw?.trim().orEmpty()
        if (t.isEmpty()) return null
        val lower = t.lowercase()
        return when {
            "quicktime" in lower || "mov" in lower || "mp4" in lower || "m4b" in lower -> "M4B"
            "mp2/3" in lower || "mpeg audio" in lower || lower == "mp3" -> "MP3"
            "flac" in lower -> "FLAC"
            "ogg" in lower -> "OGG"
            "wav" in lower -> "WAV"
            else -> t
        }
    }
}
