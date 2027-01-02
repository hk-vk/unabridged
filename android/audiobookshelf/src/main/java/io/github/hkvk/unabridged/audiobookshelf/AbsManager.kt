package io.github.hkvk.unabridged.audiobookshelf

import android.content.Context
import android.net.ConnectivityManager
import android.net.NetworkCapabilities
import android.os.Build
import io.github.hkvk.unabridged.audiobookshelf.bridge.AbsBookmark
import io.github.hkvk.unabridged.audiobookshelf.bridge.AbsClient
import io.github.hkvk.unabridged.audiobookshelf.bridge.AbsDownloadProgress
import io.github.hkvk.unabridged.audiobookshelf.bridge.AbsEpisode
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
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.Semaphore
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.sync.withPermit
import kotlinx.coroutines.withContext
import kotlinx.serialization.encodeToString
import kotlinx.serialization.json.Json

private const val SECRET_FILENAME = "audiobookshelf.secret"
private const val QUEUE_FILENAME = "abs_offline_sessions.json"
private const val BOOKS_CACHE_FILENAME = "abs_books_cache.json"
private const val EPISODES_CACHE_FILENAME = "abs_episodes_cache.json"
private const val BOOKMARKS_CACHE_FILENAME = "abs_bookmarks_cache.json"
private const val DOWNLOAD_DIR = "abs_downloads"

/**
 * Coordinates the Audiobookshelf client, encrypted token vault, library list,
 * downloads, streaming sessions, bookmarks, and offline listening queue.
 */
class AbsManager(
    private val context: Context,
    private val scope: CoroutineScope,
    /** While this is false, listening stays on this phone and the server's progress is left alone. */
    private val syncing: () -> Boolean = { true },
    private val wifiOnlyDownloads: () -> Boolean = { true },
) {
    private val json = Json { ignoreUnknownKeys = true }
    private val secretFile = AbsSecretFile(File(context.noBackupFilesDir, SECRET_FILENAME))
    private val queueFile = File(context.filesDir, QUEUE_FILENAME)
    private val booksCacheFile = File(context.filesDir, BOOKS_CACHE_FILENAME)
    private val episodesCacheFile = File(context.filesDir, EPISODES_CACHE_FILENAME)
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

    /** Known podcast episodes (opened, downloaded, or with progress), keyed by `AbsBook.id`. */
    private val _episodes = MutableStateFlow<Map<String, AbsBook>>(emptyMap())
    val episodes: StateFlow<Map<String, AbsBook>> = _episodes.asStateFlow()

    private val _refreshing = MutableStateFlow(false)
    val refreshing: StateFlow<Boolean> = _refreshing.asStateFlow()

    private val _downloads = MutableStateFlow<Map<String, AbsDownload>>(emptyMap())
    val downloads: StateFlow<Map<String, AbsDownload>> = _downloads.asStateFlow()

    private val _bookmarks = MutableStateFlow<Map<String, List<AbsBookmark>>>(emptyMap())
    val bookmarks: StateFlow<Map<String, List<AbsBookmark>>> = _bookmarks.asStateFlow()

    private val _notice = MutableStateFlow<String?>(null)
    val notice: StateFlow<String?> = _notice.asStateFlow()

    private val downloadJobs = ConcurrentHashMap<String, Job>()

    /** Many books can be asked for at once. The rest wait, rather than share the line. */
    private val downloadTurns = Semaphore(2)

    /** By [absDownloadKey]. */
    private val marksInTurn = ConcurrentHashMap<String, Mutex>()

    init {
        scope.launch(Dispatchers.IO) {
            restore()
        }
    }

    val isSyncing: Boolean get() = syncing()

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
        val cachedBooks = loadBooksCache(url)
        val cachedEpisodes = loadEpisodesCache(url)
        val cachedBookmarks = loadBookmarksCache()
        // Scan downloads before publishing books/episodes so downloaded items prepare immediately.
        scanExistingDownloads()
        cachedEpisodes?.let { _episodes.value = it }
        cachedBooks?.let { _books.value = it }
        cachedBookmarks?.let { _bookmarks.value = it }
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
            if (client !== active) return
            val synced = syncing()
            val (episodeProgress, bookProgress) = state.progress.filter { synced }.partition { it.episodeId != null }
            val progressById = bookProgress.associateBy { it.itemId }
            val episodeProgressByKey = episodeProgress.associateBy { it.itemId to it.episodeId!! }
            val bookmarksByItem = state.bookmarks.groupBy { it.itemId }
            if (synced) {
                _bookmarks.value = bookmarksByItem
                saveBookmarksCache(bookmarksByItem)
            }

            val rawItems = coroutineScope {
                libs.map { lib -> async { active.items(lib.id) } }.awaitAll().flatten()
            }
            if (client !== active) return

            // Expand items that actually have missing chapters (and weren't already checked
            // at the same updatedAtMs) with bounded concurrency. Podcasts load episodes when opened.
            val semaphore = Semaphore(6)
            val expandedById = coroutineScope {
                rawItems.mapNotNull { raw ->
                    val prev = previousById[raw.id]
                    val skip = raw.podcast ||
                        raw.chapters.isNotEmpty() ||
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
            if (client !== active) return
            // Sync may have been turned off while the server was answering.
            val books = _books.updateAndGet { known -> if (synced && syncing()) allItems else allItems.keepingProgress(known.orEmpty()) }
            saveBooksCache(books.orEmpty())
            // Hydrate only podcasts that have an active server-side episode not yet cached locally.
            val knownEpKeys = _episodes.value.values
                .mapNotNullTo(HashSet()) { ep -> ep.episodeId?.let { ep.itemId to it } }
            val activePodcastIds = episodeProgress
                .filter { it.positionMs > 0uL && !it.finished && (it.itemId to it.episodeId!!) !in knownEpKeys }
                .mapTo(HashSet()) { it.itemId }
            val hydrated = if (activePodcastIds.isNotEmpty()) {
                val showsById = allItems.filter { it.podcast && it.itemId in activePodcastIds }.associateBy { it.itemId }
                coroutineScope {
                    showsById.values.map { show ->
                        async {
                            semaphore.withPermit {
                                runCatching { active.item(show.itemId) }.getOrNull()?.episodes.orEmpty().mapNotNull { ep ->
                                    val p = episodeProgressByKey[show.itemId to ep.id]
                                    if (p != null && p.positionMs > 0uL && !p.finished) {
                                        ep.toAbsBook(show, serverUrl, p)
                                    } else null
                                }
                            }
                        }
                    }.awaitAll().flatten()
                }
            } else emptyList()
            if (client !== active) return
            if (syncing() && (episodeProgressByKey.isNotEmpty() || hydrated.isNotEmpty())) {
                val updatedEpisodes = _episodes.updateAndGet { existing ->
                    val refreshed = existing.mapValues { (_, ep) ->
                        val p = ep.episodeId?.let { episodeProgressByKey[ep.itemId to it] }
                        if (p != null && p.updatedAtMs >= ep.progressUpdatedAt) {
                            ep.copy(
                                positionMs = p.positionMs.toLong(),
                                finished = p.finished,
                                progressUpdatedAt = p.updatedAtMs,
                            )
                        } else ep
                    }
                    refreshed + hydrated.associateBy { it.id }.filter { (id, fresh) ->
                        val prev = refreshed[id]
                        prev == null || fresh.progressUpdatedAt >= prev.progressUpdatedAt
                    }
                }
                if (updatedEpisodes.isNotEmpty()) saveEpisodesCache(updatedEpisodes.values.toList())
            }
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

    /** Fetches all episodes on the server for [podcast], merges them into [episodes], and returns them newest first. */
    suspend fun episodes(podcast: AbsBook): List<AbsBook> = withContext(Dispatchers.IO) {
        val active = client ?: throw AbsException.Unauthorized("sign in to Audiobookshelf first")
        val (full, state) = coroutineScope {
            val itemDeferred = async { active.item(podcast.itemId) }
            val stateDeferred = async { runCatching { active.userState() }.getOrNull() }
            itemDeferred.await() to stateDeferred.await()
        }
        if (client !== active) throw AbsException.Unauthorized("signed out")
        val synced = syncing()
        val progressByEp = state?.progress.orEmpty().inEpisodesOf(podcast.itemId, synced)
        val serverUrl = active.serverUrl()
        val rawMapped = full.episodes
            .map { ep -> ep.toAbsBook(podcast, serverUrl, progressByEp[ep.id]) }
            .sortedByDescending { it.publishedAtMs }
        val freshIds = rawMapped.mapTo(HashSet()) { it.id }
        val downloads = _downloads.value
        val updated = _episodes.updateAndGet { existing ->
            val merged = rawMapped.associate { fresh ->
                val prev = existing[fresh.id]
                val kept = when {
                    prev == null -> fresh
                    !synced || state == null || prev.progressUpdatedAt > fresh.progressUpdatedAt -> fresh.copy(
                        positionMs = prev.positionMs,
                        finished = prev.finished,
                        progressUpdatedAt = prev.progressUpdatedAt,
                    )
                    else -> fresh
                }
                kept.id to kept
            }
            existing.filterValues { ep ->
                ep.itemId != podcast.itemId || ep.id in freshIds || ep.downloadKey in downloads
            } + merged
        }
        saveEpisodesCache(updated.values.toList())
        rawMapped.mapNotNull { updated[it.id] }
    }

    /** Looks up a known book or podcast episode by `(itemId, episodeId)`. */
    fun find(itemId: String, episodeId: String? = null): AbsBook? =
        if (episodeId == null) _books.value?.find { it.itemId == itemId }
        else _episodes.value.values.find { it.itemId == itemId && it.episodeId == episodeId }

    /** Lightweight single-item remote progress check via `GET /api/me/progress/:id/:episodeId?`. */
    suspend fun itemProgress(itemId: String, episodeId: String? = null): AbsMediaProgress? = withContext(Dispatchers.IO) {
        val active = client ?: return@withContext null
        try {
            active.itemProgress(itemId, episodeId)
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

    /** Starts a streaming session for [itemId] (or its podcast [episodeId]). */
    suspend fun startPlay(itemId: String, episodeId: String? = null): AbsPlaySession = withContext(Dispatchers.IO) {
        val active = client ?: throw AbsException.Unauthorized("sign in to Audiobookshelf first")
        val device = "${Build.MANUFACTURER} ${Build.MODEL}".trim()
        active.startPlay(itemId, episodeId, device)
    }

    /** Syncs playback position for an active streaming session, falling back on 404 or queuing offline if unreachable. */
    fun syncSession(
        itemId: String,
        episodeId: String? = null,
        sessionId: String,
        currentTimeMs: Long,
        startTimeMs: Long,
        timeListenedSecs: Long,
        durationMs: Long,
        startedAtMs: Long,
        onSessionExpired: () -> Unit = {},
    ) {
        val active = client ?: return
        if (!syncing()) return keepPlace(itemId, episodeId, currentTimeMs, durationMs)
        val now = System.currentTimeMillis()
        val (updatedBooks, updatedEpisodes) = cacheLocalProgress(itemId, episodeId, currentTimeMs, now)
        scope.launch(Dispatchers.IO) {
            updatedBooks?.let(::saveBooksCache)
            updatedEpisodes?.let { saveEpisodesCache(it.values.toList()) }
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
                            episodeId,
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
                        episodeId = episodeId,
                        durationMs = durationMs,
                        currentTimeMs = currentTimeMs,
                        timeListenedSecs = timeListenedSecs,
                        startTimeMs = startTimeMs,
                        startedAtMs = startedAtMs,
                        updatedAtMs = now,
                    ),
                )
            } catch (_: AbsException) {
                enqueueSession(
                    QueuedLocalSession(
                        id = UUID.randomUUID().toString(),
                        itemId = itemId,
                        episodeId = episodeId,
                        durationMs = durationMs,
                        currentTimeMs = currentTimeMs,
                        timeListenedSecs = timeListenedSecs,
                        startTimeMs = startTimeMs,
                        startedAtMs = startedAtMs,
                        updatedAtMs = now,
                    ),
                )
            }
        }
    }

    /** Closes an active streaming session with final position and elapsed time. */
    fun closeSession(
        sessionId: String,
        currentTimeMs: Long,
        timeListenedSecs: Long,
        durationMs: Long,
        itemId: String? = null,
        episodeId: String? = null,
    ) {
        val active = client ?: return
        val cached = itemId?.let { cacheLocalProgress(it, episodeId, currentTimeMs, System.currentTimeMillis()) }
        scope.launch(Dispatchers.IO) {
            cached?.first?.let(::saveBooksCache)
            cached?.second?.let { saveEpisodesCache(it.values.toList()) }
            // Closing a session saves its place. The server drops one that is left open.
            if (!syncing()) return@launch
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
        episodeId: String? = null,
        durationMs: Long,
        startTimeMs: Long,
        currentTimeMs: Long,
        timeListenedSecs: Long,
        startedAtMs: Long,
    ) {
        if (!syncing()) return keepPlace(itemId, episodeId, currentTimeMs, durationMs)
        val now = System.currentTimeMillis()
        val (updatedBooks, updatedEpisodes) = cacheLocalProgress(itemId, episodeId, currentTimeMs, now)
        val entry = QueuedLocalSession(
            id = UUID.randomUUID().toString(),
            itemId = itemId,
            episodeId = episodeId,
            durationMs = durationMs,
            currentTimeMs = currentTimeMs,
            timeListenedSecs = timeListenedSecs,
            startTimeMs = startTimeMs,
            startedAtMs = startedAtMs,
            updatedAtMs = now,
        )
        scope.launch(Dispatchers.IO) {
            updatedBooks?.let(::saveBooksCache)
            updatedEpisodes?.let { saveEpisodesCache(it.values.toList()) }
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

    /**
     * Keeps a place on this phone while the server isn't synced. It waits in the offline queue for when sync is
     * turned on, without the time that was listened.
     */
    private fun keepPlace(itemId: String, episodeId: String?, positionMs: Long, durationMs: Long) {
        val now = System.currentTimeMillis()
        val (updatedBooks, updatedEpisodes) = cacheLocalProgress(itemId, episodeId, positionMs, now) { it.keptAt(positionMs, durationMs, now) }
        scope.launch(Dispatchers.IO) {
            updatedBooks?.let(::saveBooksCache)
            updatedEpisodes?.let { saveEpisodesCache(it.values.toList()) }
            enqueuePlace(itemId, episodeId, positionMs, durationMs, now)
        }
    }

    private fun enqueuePlace(itemId: String, episodeId: String?, positionMs: Long, durationMs: Long, now: Long) {
        enqueueSession(
            QueuedLocalSession(
                id = UUID.randomUUID().toString(),
                itemId = itemId,
                episodeId = episodeId,
                durationMs = durationMs,
                currentTimeMs = positionMs,
                timeListenedSecs = 0L,
                startTimeMs = positionMs,
                startedAtMs = now,
                updatedAtMs = now,
            ),
        )
    }

    private fun cacheLocalProgress(
        itemId: String,
        episodeId: String?,
        positionMs: Long,
        now: Long,
        change: (AbsBook) -> AbsBook = { it.copy(positionMs = positionMs, progressUpdatedAt = now) },
    ): Pair<List<AbsBook>?, Map<String, AbsBook>?> {
        val updatedBooks = if (episodeId == null) {
            _books.updateAndGet { list ->
                list?.map {
                    if (it.itemId == itemId) change(it) else it
                }
            }
        } else null
        val updatedEpisodes = if (episodeId != null) {
            _episodes.updateAndGet { map ->
                map.mapValues { (_, ep) ->
                    if (ep.itemId == itemId && ep.episodeId == episodeId) {
                        change(ep)
                    } else ep
                }
            }
        } else null
        return updatedBooks to updatedEpisodes
    }

    /** Updates progress directly via `PATCH /api/me/progress/:id/:episodeId?` (used when user chooses "Stay here"). */
    fun setProgress(itemId: String, episodeId: String? = null, positionMs: Long, durationMs: Long) {
        val active = client ?: return
        if (!syncing()) return keepPlace(itemId, episodeId, positionMs, durationMs)
        val now = System.currentTimeMillis()
        val (updatedBooks, updatedEpisodes) = cacheLocalProgress(itemId, episodeId, positionMs, now)
        scope.launch(Dispatchers.IO) {
            updatedBooks?.let(::saveBooksCache)
            updatedEpisodes?.let { saveEpisodesCache(it.values.toList()) }
            try {
                active.setProgress(itemId, episodeId, positionMs.coerceAtLeast(0L).toULong(), durationMs.coerceAtLeast(0L).toULong(), false)
            } catch (_: AbsException) {
            }
        }
    }

    /** Marks a book or podcast episode finished or not on the server. */
    fun setFinished(itemId: String, episodeId: String? = null, positionMs: Long, durationMs: Long, finished: Boolean) {
        val active = client ?: return
        val now = System.currentTimeMillis()
        val updatedBooks = if (episodeId == null) {
            _books.updateAndGet { list ->
                list?.map {
                    if (it.itemId == itemId) {
                        it.copy(
                            finished = finished,
                            positionMs = if (finished) 0L else positionMs,
                            progressUpdatedAt = now,
                        )
                    } else it
                }
            }
        } else null
        val updatedEpisodes = if (episodeId != null) {
            _episodes.updateAndGet { map ->
                map.mapValues { (_, ep) ->
                    if (ep.itemId == itemId && ep.episodeId == episodeId) {
                        ep.copy(
                            finished = finished,
                            positionMs = if (finished) 0L else positionMs,
                            progressUpdatedAt = now,
                        )
                    } else ep
                }
            }
        } else null
        scope.launch(Dispatchers.IO) {
            updatedBooks?.let(::saveBooksCache)
            updatedEpisodes?.let { saveEpisodesCache(it.values.toList()) }
            // The server takes a book heard to its end as finished.
            val mark = QueuedLocalSession(
                id = UUID.randomUUID().toString(),
                itemId = itemId,
                episodeId = episodeId,
                durationMs = durationMs,
                currentTimeMs = if (finished) durationMs else positionMs,
                timeListenedSecs = 0L,
                startTimeMs = positionMs,
                startedAtMs = now,
                updatedAtMs = now,
            )
            if (!syncing()) return@launch enqueueSession(mark)
            // An undo right after its mark has to arrive after it.
            marksInTurn.getOrPut(absDownloadKey(itemId, episodeId)) { Mutex() }.withLock {
                var startedOver = false
                try {
                    val send = suspend {
                        active.setProgress(itemId, episodeId, positionMs.coerceAtLeast(0L).toULong(), durationMs.coerceAtLeast(0L).toULong(), finished)
                    }
                    send()
                    // Taking a finished mark back makes the server start the book over, whatever place came with it.
                    startedOver = !finished && positionMs > 0L
                    if (startedOver) send()
                    // Or an earlier mark that couldn't be sent would undo this one.
                    enqueueSession(mark, onlyWaiting = true)
                } catch (_: AbsException) {
                    // The server skips a place older than its own, and it has just started the book over.
                    enqueueSession(if (startedOver) mark.copy(updatedAtMs = System.currentTimeMillis()) else mark)
                }
            }
        }
    }

    /** Mirrors a new bookmark to the Audiobookshelf server (best-effort). */
    fun createBookmark(itemId: String, timeMs: Long, title: String) {
        if (!syncing()) return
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
        // Dropped from the saved copy at once, or that would put it back, and for good while sync is off.
        val left = _bookmarks.updateAndGet { it.without(itemId, timeMs) }
        scope.launch(Dispatchers.IO) { saveBookmarksCache(left) }
        if (!syncing()) return
        val active = client ?: return
        scope.launch(Dispatchers.IO) {
            try {
                active.deleteBookmark(itemId, timeMs.coerceAtLeast(0L).toULong())
            } catch (_: AbsException) {
            }
        }
    }

    /** Downloads every audio file of [itemId] (or the single audio file of [episodeId]), respecting Wi-Fi-only settings. */
    fun download(itemId: String, episodeId: String? = null) {
        val active = client ?: return
        val key = absDownloadKey(itemId, episodeId)
        if (downloadJobs[key]?.isActive == true) return
        if (wifiOnlyDownloads() && !onUnmeteredNetwork()) {
            _downloads.update { it + (key to AbsDownload.Failed("Waiting for Wi-Fi")) }
            return
        }
        val job = scope.launch(Dispatchers.IO) {
            _downloads.update { it + (key to AbsDownload.Waiting) }
            var hasTurn = false
            try {
                downloadTurns.acquire()
                hasTurn = true
                val cachedEp = episodeId?.let { find(itemId, it) }
                val (full, files) = if (episodeId != null && cachedEp?.audioIno != null) {
                    null to listOf(
                        io.github.hkvk.unabridged.audiobookshelf.bridge.AbsAudioFile(
                            ino = cachedEp.audioIno,
                            index = 0u,
                            filename = cachedEp.audioFilename.orEmpty(),
                            sizeBytes = cachedEp.sizeBytes.coerceAtLeast(0L).toULong(),
                            durationMs = cachedEp.durationMs.coerceAtLeast(0L).toULong(),
                            mimeType = "audio/mpeg",
                            codec = cachedEp.audioCodec,
                            bitRate = cachedEp.audioBitRate?.toUInt(),
                            channels = null,
                            format = cachedEp.audioFormat,
                        ),
                    )
                } else {
                    val fetched = active.item(itemId)
                    val list = if (episodeId != null) {
                        val ep = fetched.episodes.find { it.id == episodeId }
                        if (ep == null) {
                            _downloads.update { it + (key to AbsDownload.Failed("Episode not found on server.")) }
                            return@launch
                        }
                        listOf(ep.audioFile)
                    } else {
                        fetched.audioFiles.sortedBy { it.index }
                    }
                    fetched to list
                }
                if (files.isEmpty()) {
                    _downloads.update { it + (key to AbsDownload.Failed("Server returned no audio files.")) }
                    return@launch
                }
                val dir = File(downloadsRoot, safeItemKey(key)).apply { mkdirs() }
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
                    _downloads.update { it + (key to AbsDownload.Running(baseDone, total)) }
                    val progress = object : AbsDownloadProgress {
                        override fun onProgress(downloadedBytes: ULong, totalBytes: ULong) {
                            val current = baseDone + downloadedBytes.toLong()
                            val expected = maxOf(total, baseDone + totalBytes.toLong(), current)
                            _downloads.update { it + (key to AbsDownload.Running(current, expected)) }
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
                if (episodeId == null && full != null && full.chapters.isNotEmpty()) {
                    _books.update { list ->
                        list?.map { b ->
                            if (b.itemId == itemId) b.copy(chapters = full.chapters, chaptersChecked = true) else b
                        }
                    }
                }
                _downloads.update { it + (key to AbsDownload.Done(savedParts)) }
            } catch (_: CancellationException) {
                if (client != null) {
                    val running = _downloads.value[key] as? AbsDownload.Running
                    val frac = if (running != null && running.totalBytes > 0L) {
                        (running.downloadedBytes.toFloat() / running.totalBytes.toFloat()).coerceIn(0f, 1f)
                    } else 0f
                    _downloads.update { it + (key to AbsDownload.Paused(frac)) }
                }
            } catch (e: AbsException) {
                if (client != null) {
                    _downloads.update { it + (key to AbsDownload.Failed(e.message ?: "Download failed")) }
                }
            } finally {
                if (hasTurn) downloadTurns.release()
                val thisJob = coroutineContext[Job]
                if (thisJob != null) {
                    downloadJobs.remove(key, thisJob)
                }
            }
        }
        downloadJobs[key] = job
    }

    /** Pauses an active download, keeping partial bytes for resume. Leaves job in map until settled so removeDownload joins cleanly. */
    fun pauseDownload(itemId: String, episodeId: String? = null) {
        downloadJobs[absDownloadKey(itemId, episodeId)]?.cancel()
    }

    /** Deletes downloaded files for [itemId] (or [episodeId]), waiting for any active job to stop first so Paused can't race back. */
    fun removeDownload(itemId: String, episodeId: String? = null) {
        val key = absDownloadKey(itemId, episodeId)
        val job = downloadJobs.remove(key)
        job?.cancel()
        scope.launch(Dispatchers.IO) {
            job?.join()
            File(downloadsRoot, safeItemKey(key)).deleteRecursively()
            _downloads.update { it - key }
        }
    }

    /** Returns local downloaded parts for [itemId] (or [episodeId]), if complete. */
    fun downloadedParts(itemId: String, episodeId: String? = null): List<AbsDownloadedPart>? =
        (_downloads.value[absDownloadKey(itemId, episodeId)] as? AbsDownload.Done)?.parts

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
        _episodes.value = emptyMap()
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

    private fun loadEpisodesCache(expectedServerUrl: String): Map<String, AbsBook>? = synchronized(cacheLock) {
        try {
            if (!episodesCacheFile.isFile) return null
            val decoded = json.decodeFromString<List<CachedAbsBook>>(episodesCacheFile.readText())
            decoded.map { it.toAbsBook() }
                .filter { it.serverUrl == expectedServerUrl && it.episodeId != null }
                .associateBy { it.id }
                .takeIf { it.isNotEmpty() }
        } catch (_: Exception) {
            null
        }
    }

    private fun saveEpisodesCache(episodes: List<AbsBook>) = synchronized(cacheLock) {
        runCatching {
            if (episodes.isEmpty()) {
                episodesCacheFile.delete()
                return@runCatching
            }
            val tmp = File("${episodesCacheFile.path}.tmp.${UUID.randomUUID()}")
            // Omit show-note HTML descriptions from the episode cache to keep writes compact.
            tmp.writeText(json.encodeToString(episodes.map { it.copy(description = null, descriptionPlain = null).toCached() }))
            if (!tmp.renameTo(episodesCacheFile)) tmp.delete()
        }
    }

    private fun clearCaches() = synchronized(cacheLock) {
        booksCacheFile.delete()
        episodesCacheFile.delete()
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

    private fun enqueueSession(entry: QueuedLocalSession, onlyWaiting: Boolean = false) {
        synchronized(queueLock) {
            saveQueueLocked(loadQueueLocked().adding(entry, onlyWaiting))
        }
    }

    private suspend fun flushOfflineSessions(active: AbsClient) {
        val snapshot = synchronized(queueLock) { loadQueueLocked() }
        if (snapshot.isEmpty()) return
        // Track id -> flushed updatedAtMs so concurrently coalesced newer updates survive.
        val resolved = HashMap<String, Long>()
        for (entry in snapshot) {
            // Sync may be turned off partway. The rest waits.
            if (!syncing()) break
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
        episodeId = episodeId,
        durationMs = durationMs.coerceAtLeast(0L).toULong(),
        currentTimeMs = currentTimeMs.coerceAtLeast(0L).toULong(),
        timeListenedSecs = timeListenedSecs.coerceAtLeast(0L).toULong(),
        startTimeMs = startTimeMs.coerceAtLeast(0L).toULong(),
        startedAtMs = startedAtMs,
        updatedAtMs = updatedAtMs,
    )

    private fun AbsEpisode.toAbsBook(podcast: AbsBook, serverUrl: String, p: AbsMediaProgress?): AbsBook = AbsBook(
        serverUrl = serverUrl,
        itemId = podcast.itemId,
        episodeId = id,
        libraryId = podcast.libraryId,
        title = title,
        subtitle = subtitle,
        author = podcast.title.ifBlank { podcast.author },
        narrator = "",
        series = emptyList(),
        description = description,
        descriptionPlain = null,
        publishedAtMs = publishedAtMs,
        durationMs = durationMs.toLong(),
        addedAt = publishedAtMs.takeIf { it > 0L } ?: podcast.addedAt,
        updatedAt = podcast.updatedAt,
        sizeBytes = audioFile.sizeBytes.toLong(),
        hasCover = podcast.hasCover,
        podcast = false,
        hasEbook = false,
        audioCodec = audioFile.codec,
        audioBitRate = audioFile.bitRate?.toInt(),
        audioFormat = cleanAudioFormat(audioFile.format),
        numAudioFiles = 1,
        audioIno = audioFile.ino,
        audioFilename = audioFile.filename,
        chaptersChecked = true,
        chapters = chapters,
        positionMs = p?.positionMs?.toLong() ?: 0L,
        finished = p?.finished ?: false,
        progressUpdatedAt = p?.updatedAtMs ?: 0L,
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
