package io.github.hkvk.unabridged.audiobookshelf

import android.content.Context
import android.net.ConnectivityManager
import android.net.NetworkCapabilities
import android.os.Build
import io.github.hkvk.unabridged.audiobookshelf.bridge.AbsBookmark
import io.github.hkvk.unabridged.audiobookshelf.bridge.AbsClient
import io.github.hkvk.unabridged.audiobookshelf.bridge.AbsException
import io.github.hkvk.unabridged.audiobookshelf.bridge.AbsPlaySession
import io.github.hkvk.unabridged.audiobookshelf.bridge.AbsServerStatus
import io.github.hkvk.unabridged.audiobookshelf.bridge.AbsSessionLocal
import io.github.hkvk.unabridged.audiobookshelf.bridge.probeServer
import io.github.hkvk.unabridged.audiobookshelf.bridge.restoreAbsClient
import io.github.hkvk.unabridged.audiobookshelf.bridge.signInAbs
import java.io.File
import java.util.UUID
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.serialization.encodeToString
import kotlinx.serialization.json.Json

private const val SECRET_FILENAME = "audiobookshelf.secret"
private const val QUEUE_FILENAME = "abs_offline_sessions.json"
private const val DOWNLOAD_DIR = "abs_downloads"

/**
 * Coordinates the Audiobookshelf client, encrypted token vault, library list,
 * downloads, streaming sessions, and offline listening queue.
 */
class AbsManager(
    private val context: Context,
    private val scope: CoroutineScope,
    private val wifiOnlyDownloads: () -> Boolean = { true },
) {
    private val json = Json { ignoreUnknownKeys = true }
    private val secretFile = AbsSecretFile(File(context.noBackupFilesDir, SECRET_FILENAME))
    private val queueFile = File(context.filesDir, QUEUE_FILENAME)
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

    private val downloadJobs = mutableMapOf<String, Job>()

    init {
        scope.launch(Dispatchers.IO) {
            restore()
        }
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
        scanExistingDownloads(url)
        refresh()
    }

    /** Returns the current server URL and Bearer access token for Media3 headers. */
    fun authHeaderFor(url: String): Pair<String, String>? {
        val current = client ?: return null
        val server = current.serverUrl()
        if (!url.startsWith(server)) return null
        return "Authorization" to "Bearer ${current.accessToken()}"
    }

    /** Refreshes the access token synchronously when Media3 hits HTTP 401. */
    fun refreshAuthHeaderFor(url: String): Pair<String, String>? {
        val current = client ?: return null
        val server = current.serverUrl()
        if (!url.startsWith(server)) return null
        return try {
            val token = kotlinx.coroutines.runBlocking { current.refreshAuth() }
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
        scanExistingDownloads(url)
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
            val libs = active.libraries()
            val state = active.userState()
            val progressById = state.progress.associateBy { it.itemId }
            _bookmarks.value = state.bookmarks.groupBy { it.itemId }

            val allItems = mutableListOf<AbsBook>()
            val serverUrl = active.serverUrl()
            for (lib in libs) {
                val items = active.items(lib.id)
                for (raw in items) {
                    val item = if (raw.chapters.isEmpty()) {
                        try {
                            val expanded = active.item(raw.id)
                            if (expanded.chapters.isNotEmpty()) expanded else raw
                        } catch (_: AbsException) {
                            raw
                        }
                    } else {
                        raw
                    }
                    val p = progressById[item.id]
                    allItems.add(
                        AbsBook(
                            serverUrl = serverUrl,
                            itemId = item.id,
                            libraryId = item.libraryId,
                            title = item.title,
                            author = item.author,
                            narrator = item.narrator,
                            series = item.series,
                            description = item.description,
                            durationMs = item.durationMs.toLong(),
                            addedAt = item.addedAtMs,
                            updatedAt = item.updatedAtMs,
                            sizeBytes = item.sizeBytes.toLong(),
                            hasCover = item.hasCover,
                            podcast = item.podcast,
                            hasEbook = item.hasEbook,
                            chapters = item.chapters,
                            positionMs = p?.positionMs?.toLong() ?: 0L,
                            finished = p?.finished ?: false,
                            progressUpdatedAt = p?.updatedAtMs ?: 0L,
                        ),
                    )
                }
            }
            _books.value = allItems
            _account.update { acc ->
                if (acc is AbsAccount.Connected) acc.copy(offline = false) else acc
            }
        } catch (e: AbsException.Offline) {
            _account.update { acc ->
                if (acc is AbsAccount.Connected) acc.copy(offline = true) else acc
            }
        } catch (_: AbsException) {
            // Keep cached books visible if a refresh fails temporarily.
        } finally {
            _refreshing.value = false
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

    /** Downloads and caches the cover for [itemId], returning its local [File] or null. */
    suspend fun coverFile(itemId: String, width: Int = 600): File? = withContext(Dispatchers.IO) {
        val dir = File(context.cacheDir, "abs_covers").apply { mkdirs() }
        val file = File(dir, "$itemId.jpg")
        if (file.isFile && file.length() > 0L) return@withContext file
        val bytes = cover(itemId, width) ?: return@withContext null
        if (bytes.isEmpty()) return@withContext null
        runCatching {
            val tmp = File(file.path + ".tmp")
            tmp.writeBytes(bytes)
            tmp.renameTo(file)
            file
        }.getOrNull()
    }

    /** Starts a streaming session for [itemId]. */
    suspend fun startPlay(itemId: String): AbsPlaySession = withContext(Dispatchers.IO) {
        val active = client ?: throw AbsException.Unauthorized("sign in to Audiobookshelf first")
        val device = "${Build.MANUFACTURER} ${Build.MODEL}".trim()
        active.startPlay(itemId, device)
    }

    /** Syncs playback position for an active streaming session. */
    fun syncSession(sessionId: String, currentTimeMs: Long, timeListenedSecs: Long, durationMs: Long) {
        val active = client ?: return
        scope.launch(Dispatchers.IO) {
            try {
                active.syncSession(sessionId, currentTimeMs.toULong(), timeListenedSecs.toULong(), durationMs.toULong())
            } catch (_: AbsException) {
            }
        }
    }

    /** Closes an active streaming session. */
    fun closeSession(sessionId: String, currentTimeMs: Long, timeListenedSecs: Long, durationMs: Long) {
        val active = client ?: return
        scope.launch(Dispatchers.IO) {
            try {
                active.closeSession(sessionId, currentTimeMs.toULong(), timeListenedSecs.toULong(), durationMs.toULong())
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

    /** Marks a book finished or not on the server. */
    fun setFinished(itemId: String, positionMs: Long, durationMs: Long, finished: Boolean) {
        val active = client ?: return
        _books.update { list ->
            list?.map { if (it.itemId == itemId) it.copy(finished = finished, positionMs = if (finished) 0L else positionMs, progressUpdatedAt = System.currentTimeMillis()) else it }
        }
        scope.launch(Dispatchers.IO) {
            try {
                active.setProgress(itemId, positionMs.toULong(), durationMs.toULong(), finished)
            } catch (_: AbsException) {
            }
        }
    }

    /** Downloads every audio file of [itemId], respecting Wi-Fi-only settings. */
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
                val dir = File(downloadsRoot, itemId).apply { mkdirs() }
                val total = full.audioFiles.sumOf { it.sizeBytes.toLong() }.coerceAtLeast(1L)
                var doneBytes = 0L
                val savedParts = mutableListOf<AbsDownloadedPart>()
                for (audioFile in full.audioFiles) {
                    val safeName = audioFile.filename.ifEmpty { "part_${audioFile.index}.audio" }.replace("/", "_")
                    val target = File(dir, safeName)
                    _downloads.update { it + (itemId to AbsDownload.Running(doneBytes, total)) }
                    val ev = active.downloadFile(itemId, audioFile.ino, target.absolutePath)
                    doneBytes += ev.downloadedBytes.toLong()
                    savedParts.add(AbsDownloadedPart(target.absolutePath, audioFile.durationMs.toLong()))
                }
                val manifest = File(dir, "parts.json")
                val tmp = File(dir, "parts.json.tmp")
                tmp.writeText(json.encodeToString(savedParts))
                tmp.renameTo(manifest)
                _downloads.update { it + (itemId to AbsDownload.Done(savedParts)) }
            } catch (_: kotlinx.coroutines.CancellationException) {
                _downloads.update { it + (itemId to AbsDownload.Paused) }
            } catch (e: AbsException) {
                _downloads.update { it + (itemId to AbsDownload.Failed(e.message ?: "Download failed")) }
            }
        }
        downloadJobs[itemId] = job
    }

    /** Pauses an active download, keeping partial bytes for resume. */
    fun pauseDownload(itemId: String) {
        downloadJobs.remove(itemId)?.cancel()
    }

    /** Deletes downloaded files for [itemId]. */
    fun removeDownload(itemId: String) {
        downloadJobs.remove(itemId)?.cancel()
        scope.launch(Dispatchers.IO) {
            File(downloadsRoot, itemId).deleteRecursively()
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

    private fun scanExistingDownloads(serverUrl: String) {
        val dirs = downloadsRoot.listFiles()?.filter { it.isDirectory } ?: return
        val found = mutableMapOf<String, AbsDownload>()
        for (dir in dirs) {
            val manifest = File(dir, "parts.json")
            val parts = if (manifest.isFile) {
                runCatching { json.decodeFromString<List<AbsDownloadedPart>>(manifest.readText()) }
                    .getOrNull()
                    ?.filter { File(it.path).isFile }
            } else {
                null
            }
            if (!parts.isNullOrEmpty()) {
                found[dir.name] = AbsDownload.Done(parts)
            } else {
                val files = dir.listFiles()
                    ?.filter { it.isFile && it.length() > 0 && !it.name.endsWith(".json") && !it.name.endsWith(".tmp") }
                    ?.sortedBy { it.name }
                    ?: continue
                if (files.isNotEmpty()) {
                    found[dir.name] = AbsDownload.Done(files.map { AbsDownloadedPart(it.absolutePath, 0L) })
                }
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

    private fun loadQueue(): List<QueuedLocalSession> = try {
        if (!queueFile.exists()) emptyList()
        else json.decodeFromString<List<QueuedLocalSession>>(queueFile.readText())
    } catch (_: Exception) {
        emptyList()
    }

    private fun saveQueue(list: List<QueuedLocalSession>) {
        runCatching {
            val tmp = File(queueFile.path + ".tmp")
            tmp.writeText(json.encodeToString(list))
            tmp.renameTo(queueFile)
        }
    }

    private fun enqueueSession(entry: QueuedLocalSession) {
        saveQueue(loadQueue() + entry)
    }

    private suspend fun flushOfflineSessions(active: AbsClient) {
        val queue = loadQueue()
        if (queue.isEmpty()) return
        val remaining = mutableListOf<QueuedLocalSession>()
        for (entry in queue) {
            try {
                active.reportLocalSession(entry.toBridge())
            } catch (_: AbsException) {
                remaining.add(entry)
            }
        }
        saveQueue(remaining)
    }

    private fun QueuedLocalSession.toBridge() = AbsSessionLocal(
        id = id,
        itemId = itemId,
        durationMs = durationMs.toULong(),
        currentTimeMs = currentTimeMs.toULong(),
        timeListenedSecs = timeListenedSecs.toULong(),
        startTimeMs = startTimeMs.toULong(),
        startedAtMs = startedAtMs,
        updatedAtMs = updatedAtMs,
    )
}
