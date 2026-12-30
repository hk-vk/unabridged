package io.github.hkvk.unabridged.audible

import android.os.SystemClock
import java.io.File
import java.util.concurrent.ConcurrentHashMap
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext

private const val REFRESH_EVERY_MS = 60_000L
private const val PODCAST_CHECK_EVERY_MS = 5 * 60_000L

/** Hold a locally-made finished mark through lagging library() responses even after MarkSync finishes. */
private const val RECENT_MARK_HOLD_MS = 120_000L

/** The signed-in listener's books. The last list Audible sent is kept, so it opens offline. */
class AudibleLibrary internal constructor(
    private val covers: Covers,
    private val listening: Listening,
    private val scope: CoroutineScope,
) {
    private val _books = MutableStateFlow<List<AudibleBook>?>(null)
    private val _episodes = MutableStateFlow<Map<String, AudibleBook>>(emptyMap())
    private val _refreshing = MutableStateFlow(false)
    private val oneRefresh = Mutex()
    private val episodesWriteLock = Mutex()
    private val recentMarks = ConcurrentHashMap<String, Pair<Boolean, Long>>()
    private val recentlyAdded = ConcurrentHashMap<String, Pair<AudibleBook, Long>>()
    private val keptEpisodes = ConcurrentHashMap.newKeySet<String>()

    @Volatile
    private var shelf: Shelf? = null
    private var refreshedAt: Long? = null
    private var podcastsCheckedAt: Long? = null
    private var podcastCheckJob: kotlinx.coroutines.Job? = null

    /** The latest added first. Null until it is known, and when signed out. */
    val books: StateFlow<List<AudibleBook>?> = _books.asStateFlow()

    /** Known podcast episodes (opened, played, downloaded, or marked), keyed by ASIN. */
    val episodes: StateFlow<Map<String, AudibleBook>> = _episodes.asStateFlow()

    val refreshing: StateFlow<Boolean> = _refreshing.asStateFlow()

    internal suspend fun open(shelf: Shelf) = withContext(Dispatchers.IO) {
        this@AudibleLibrary.shelf = shelf
        refreshedAt = null
        podcastsCheckedAt = null
        podcastCheckJob?.cancel()
        podcastCheckJob = null
        recentMarks.clear()
        recentlyAdded.clear()
        keptEpisodes.clear()
        val waiting = listening.waitingMarks
        // Read both caches from disk before publishing so cover lookup for parentAsin
        // and reopenLast()/catchUp() both see consistent state without a disk-I/O gap.
        val savedEpisodes = shelf.episodes.read().orEmpty().applyingWaitingMarks(waiting)
        val savedBooks = shelf.library.read()?.applyingWaitingMarks(waiting)
        keptEpisodes.addAll(savedEpisodes.map { it.asin })
        _episodes.value = savedEpisodes.associateBy { it.asin }
        _books.value = savedBooks
        scope.launch {
            try {
                refresh()
            } catch (_: AudibleException) {
                // The screen asks again, and says what is wrong if it still is.
            }
        }
    }

    internal fun close() {
        shelf = null
        podcastCheckJob?.cancel()
        podcastCheckJob = null
        podcastsCheckedAt = null
        recentMarks.clear()
        recentlyAdded.clear()
        keptEpisodes.clear()
        _books.value = null
        _episodes.value = emptyMap()
    }

    /** Asks Audible for the list again, at most once a minute unless [force]d. */
    suspend fun refresh(force: Boolean = false): Unit = oneRefresh.withLock {
        val shelf = shelf ?: return
        listening.sendWaiting()
        val now = SystemClock.elapsedRealtime()
        if (!force && refreshedAt?.let { now - it < REFRESH_EVERY_MS } == true) return
        _refreshing.value = true
        try {
            // One that reached Audible while the list was on its way may be missing from it.
            val marks = listening.waitingMarks.keys
            val recentBefore = recentMarks.toMap()
            val fetched = bridged { shelf.account.library() }.map { it.toAudibleBook() }
            if (this.shelf !== shelf) return
            refreshedAt = now
            val wallNow = System.currentTimeMillis()
            val heldRecent = buildSet {
                for ((asin, mark) in (recentBefore + recentMarks)) {
                    val (finished, at) = mark
                    val remote = fetched.find { it.asin == asin }
                    val remoteCaughtUp = remote != null && remote.finished == finished
                    val remoteIsNewer = remote?.markedAt != null && remote.markedAt > at
                    if (remoteCaughtUp || remoteIsNewer || wallNow - at >= RECENT_MARK_HOLD_MS) {
                        recentMarks.remove(asin, mark)
                    } else {
                        add(asin)
                    }
                }
            }
            val missingRecent = buildList {
                for ((asin, entry) in recentlyAdded) {
                    val (book, at) = entry
                    if (fetched.any { it.asin == asin } || wallNow - at >= RECENT_MARK_HOLD_MS) {
                        recentlyAdded.remove(asin, entry)
                    } else {
                        add(book)
                    }
                }
            }
            val books = (missingRecent + fetched).keepingMarks(marks + listening.waitingMarks.keys + heldRecent, _books.value.orEmpty())
            _books.value = books
            withContext(Dispatchers.IO) { shelf.library.write(books) }
            val startedAsins = books.filter { it.progress > 0 && !it.finished }.map { it.asin } +
                _episodes.value.values.filter { !it.finished && it.asin in keptEpisodes }.map { it.asin }
            listening.check(startedAsins.distinct())
            // Check newest episodes of owned podcast shows (throttled, cancellable) so episodes
            // started on another device show up in Continue Listening without flooding the API.
            val shows = books.filter { it.hasEpisodes }.take(10)
            val shouldCheckPodcasts = shows.isNotEmpty() &&
                (podcastsCheckedAt == null || now - podcastsCheckedAt!! >= PODCAST_CHECK_EVERY_MS)
            if (shouldCheckPodcasts) {
                podcastsCheckedAt = now
                podcastCheckJob?.cancel()
                podcastCheckJob = scope.launch(Dispatchers.IO) {
                    var anyNew = false
                    for (show in shows) {
                        if (this@AudibleLibrary.shelf !== shelf) break
                        try {
                            val page = episodes(show, oldestFirst = false, after = null, includeFinished = false)
                            if (this@AudibleLibrary.shelf !== shelf) break
                            for (ep in page.episodes) {
                                if (ep.progress > 0f && !ep.finished && keptEpisodes.add(ep.asin)) {
                                    anyNew = true
                                }
                            }
                        } catch (_: AudibleException) {
                        }
                    }
                    if (anyNew && this@AudibleLibrary.shelf === shelf) saveKeptEpisodes(shelf)
                }
            }
        } finally {
            _refreshing.value = false
        }
    }

    /** Adds an Included/Free title directly to the library and updates the shelf immediately. */
    suspend fun add(asin: String, fallback: BookDetails? = null) {
        val shelf = shelf ?: throw AudibleException(Problem.SignedOut, "nobody is signed in")
        val added = bridged { shelf.account.addToLibrary(asin) }?.toAudibleBook()
            ?: fallback?.let { details ->
                AudibleBook(
                    asin = details.asin,
                    title = details.title,
                    subtitle = details.subtitle,
                    authors = details.authors,
                    narrators = details.narrators,
                    series = details.series,
                    lengthMs = details.lengthMs ?: 0L,
                    coverUrl = details.coverUrl,
                    progress = 0f,
                    finished = false,
                    addedAt = System.currentTimeMillis(),
                    downloadable = true,
                    largeCoverUrl = details.largeCoverUrl,
                    podcast = details.podcast,
                    hasEpisodes = details.hasEpisodes,
                    releaseDate = details.releaseDate,
                )
            }
        if (added != null && this.shelf === shelf) {
            recentlyAdded[asin] = added to System.currentTimeMillis()
            _books.update { all ->
                val current = all.orEmpty()
                if (current.any { it.asin == asin }) current else listOf(added) + current
            }
            oneRefresh.withLock {
                val books = _books.value
                if (books != null && this@AudibleLibrary.shelf === shelf) withContext(Dispatchers.IO) { shelf.library.write(books) }
            }
        }
        try {
            refresh(force = true)
        } catch (error: AudibleException) {
            if (added == null) throw error
        }
    }

    /** Fetches a page of [podcast]'s episodes from Audible, keeping known marks and progress. */
    suspend fun episodes(
        podcast: AudibleBook,
        oldestFirst: Boolean,
        after: AudibleEpisodeCursor? = null,
        includeFinished: Boolean = true,
    ): AudibleEpisodePage {
        val shelf = shelf ?: throw AudibleException(Problem.SignedOut, "nobody is signed in")
        val recentBefore = recentMarks.toMap()
        val page = bridged {
            shelf.account.episodes(podcast.asin, podcast.title, episodeOrder(oldestFirst), after?.bridge, includeFinished)
        }
        if (this.shelf !== shelf) throw AudibleException(Problem.SignedOut, "nobody is signed in")
        val waiting = listening.waitingMarks
        val fetched = page.episodes.map { it.toAudibleBook() }
        val wallNow = System.currentTimeMillis()
        val fetchedByAsin = fetched.associateBy { it.asin }
        val heldRecent = buildSet {
            for ((asin, mark) in (recentBefore + recentMarks)) {
                val remote = fetchedByAsin[asin] ?: continue
                val (finished, at) = mark
                val remoteCaughtUp = remote.finished == finished
                val remoteIsNewer = remote.markedAt != null && remote.markedAt > at
                if (remoteCaughtUp || remoteIsNewer || wallNow - at >= RECENT_MARK_HOLD_MS) {
                    recentMarks.remove(asin, mark)
                } else {
                    add(asin)
                }
            }
        }
        val existing = _episodes.value
        val items = fetched
            .keepingMarks(waiting.keys + heldRecent, existing.values.toList())
            .applyingWaitingMarks(waiting)
        _episodes.update { current -> current + items.associateBy { it.asin } }
        var addedKept = false
        for (ep in items) {
            if (ep.progress > 0f && !ep.finished && keptEpisodes.add(ep.asin)) {
                addedKept = true
            }
        }
        if (addedKept || items.any { it.asin in keptEpisodes }) saveKeptEpisodes(shelf)
        val started = items.filter { it.progress > 0 && !it.finished }.map { it.asin }
        if (started.isNotEmpty()) listening.check(started)
        return AudibleEpisodePage(
            episodes = items,
            total = page.total.toInt(),
            next = page.next?.let { AudibleEpisodeCursor(it.page, it.backwards) },
        )
    }

    /** Persists an episode so its title and metadata survive app restarts (e.g. when played, downloaded, or marked). */
    fun keepEpisode(episode: AudibleBook) {
        val shelf = shelf ?: return
        keptEpisodes.add(episode.asin)
        _episodes.update { it + (episode.asin to (it[episode.asin] ?: episode)) }
        saveKeptEpisodes(shelf)
    }

    /** Finds a book or known podcast episode by ASIN. */
    fun find(asin: String): AudibleBook? = _books.value?.find { it.asin == asin } ?: _episodes.value[asin]

    /** Finds a book or known podcast episode by Unabridged ID (`audible:<asin>`). */
    fun findById(id: String): AudibleBook? =
        _books.value?.find { it.id == id } ?: _episodes.value.values.find { it.id == id }

    /** Marks a book or podcast episode finished or not, here at once and on Audible when it can be reached. */
    fun setFinished(asin: String, finished: Boolean) {
        val shelf = shelf ?: return
        val now = System.currentTimeMillis()
        recentMarks[asin] = finished to now
        listening.mark(asin, finished)
        _books.update { all -> all?.map { if (it.asin == asin) it.copy(finished = finished, markedAt = now) else it } }
        var episodeUpdated = false
        _episodes.update { all ->
            val ep = all[asin] ?: return@update all
            episodeUpdated = true
            keptEpisodes.add(asin)
            all + (asin to ep.copy(finished = finished, markedAt = now))
        }
        scope.launch {
            oneRefresh.withLock {
                val books = _books.value
                if (books != null && this@AudibleLibrary.shelf === shelf) withContext(Dispatchers.IO) { shelf.library.write(books) }
            }
        }
        if (episodeUpdated) saveKeptEpisodes(shelf)
    }

    private fun saveKeptEpisodes(shelf: Shelf) {
        scope.launch {
            episodesWriteLock.withLock {
                if (this@AudibleLibrary.shelf !== shelf) return@withLock
                val kept = _episodes.value.filterKeys { it in keptEpisodes }.values.toList()
                withContext(Dispatchers.IO) { shelf.episodes.write(kept) }
            }
        }
    }

    /** The cover, about 500 pixels wide, or null when it can't be had now. */
    suspend fun cover(book: AudibleBook): File? {
        val url = book.coverUrl ?: book.parentAsin?.let { find(it)?.coverUrl }
        val key = if (book.coverUrl != null) book.asin else (book.parentAsin ?: book.asin)
        return covers.file(key, url)
    }

    /** The cover for the player and the lock screen, over 1000 pixels wide when Audible has one. */
    suspend fun largeCover(book: AudibleBook): File? {
        val url = book.largeCoverUrl ?: book.parentAsin?.let { find(it)?.largeCoverUrl }
        val key = if (book.largeCoverUrl != null) book.asin else (book.parentAsin ?: book.asin)
        return covers.large(key, url)
    }
}
