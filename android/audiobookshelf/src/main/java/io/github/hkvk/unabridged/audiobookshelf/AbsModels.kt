package io.github.hkvk.unabridged.audiobookshelf

import io.github.hkvk.unabridged.audiobookshelf.bridge.AbsBookmark
import io.github.hkvk.unabridged.audiobookshelf.bridge.AbsChapter
import io.github.hkvk.unabridged.audiobookshelf.bridge.AbsMediaProgress
import io.github.hkvk.unabridged.audiobookshelf.bridge.AbsSeries
import java.net.URI
import kotlinx.serialization.Serializable

const val ABS_PREFIX = "abs:"

/** Builds the canonical Unabridged book ID for an Audiobookshelf item. */
fun absBookId(serverUrl: String, itemId: String): String = "$ABS_PREFIX${serverHostKey(serverUrl)}:$itemId"

/** Builds the canonical Unabridged ID for an Audiobookshelf podcast episode. */
fun absEpisodeId(serverUrl: String, itemId: String, episodeId: String): String =
    "$ABS_PREFIX${serverHostKey(serverUrl)}:$itemId~$episodeId"

/** Safe single-segment key used for download maps and local folder names. */
fun absDownloadKey(itemId: String, episodeId: String?): String =
    if (episodeId != null) "${itemId}__${episodeId}" else itemId

/** Parsed server host, item ID, and optional podcast episode ID from an `abs:` ID. */
data class AbsRef(val host: String, val itemId: String, val episodeId: String? = null) {
    val downloadKey: String get() = absDownloadKey(itemId, episodeId)
}

/** Extracts [AbsRef] from `abs:<host>:<itemId>` or `abs:<host>:<itemId>~<episodeId>`, or null. */
fun parseAbsId(bookId: String): AbsRef? {
    if (!bookId.startsWith(ABS_PREFIX)) return null
    val rest = bookId.removePrefix(ABS_PREFIX)
    val sep = rest.lastIndexOf(':')
    if (sep <= 0 || sep == rest.lastIndex) return null
    val host = rest.substring(0, sep)
    val tail = rest.substring(sep + 1)
    val tilde = tail.indexOf('~')
    return if (tilde > 0 && tilde < tail.lastIndex) {
        AbsRef(host, tail.substring(0, tilde), tail.substring(tilde + 1))
    } else {
        AbsRef(host, tail, null)
    }
}

/** Extracts `(serverKey, itemId)` from an `abs:<host>:<itemId>` ID, or null. */
fun parseAbsBookId(bookId: String): Pair<String, String>? =
    parseAbsId(bookId)?.let { it.host to it.itemId }

/** True when [bookId] belongs to an Audiobookshelf server. */
fun isAbsBookId(bookId: String): Boolean = bookId.startsWith(ABS_PREFIX)

/** Stable display host key for a server URL (e.g. `books.example.com`). */
fun serverHostKey(serverUrl: String): String = try {
    val uri = URI(serverUrl)
    val host = uri.host ?: serverUrl.removePrefix("https://").removePrefix("http://").substringBefore("/")
    val port = uri.port
    if (port > 0 && port != 80 && port != 443) "$host:$port" else host
} catch (_: Exception) {
    serverUrl.removePrefix("https://").removePrefix("http://").substringBefore("/")
}

/** Current connection state for the configured Audiobookshelf server. */
sealed interface AbsAccount {
    data object SignedOut : AbsAccount
    data class Connected(
        val serverUrl: String,
        val host: String,
        val username: String,
        val isHttp: Boolean,
        val offline: Boolean = false,
    ) : AbsAccount
}

/** One book or podcast episode from an Audiobookshelf server ready for Unabridged's shelf. */
data class AbsBook(
    val serverUrl: String,
    val itemId: String,
    val episodeId: String? = null,
    val libraryId: String,
    val title: String,
    val subtitle: String? = null,
    val author: String,
    val narrator: String,
    val series: List<AbsSeries>,
    val description: String?,
    val descriptionPlain: String? = null,
    val publishedYear: String? = null,
    val publishedDate: String? = null,
    val publishedAtMs: Long = 0L,
    val publisher: String? = null,
    val language: String? = null,
    val isbn: String? = null,
    val catalogAsin: String? = null,
    val genres: List<String> = emptyList(),
    val tags: List<String> = emptyList(),
    val abridged: Boolean? = null,
    val explicit: Boolean? = null,
    val durationMs: Long,
    val addedAt: Long,
    val updatedAt: Long,
    val sizeBytes: Long,
    val hasCover: Boolean,
    val podcast: Boolean,
    val hasEbook: Boolean,
    val ebookFormat: String? = null,
    val audioCodec: String? = null,
    val audioBitRate: Int? = null,
    val audioFormat: String? = null,
    val numAudioFiles: Int? = null,
    val audioIno: String? = null,
    val audioFilename: String? = null,
    val chaptersChecked: Boolean = false,
    val chapters: List<AbsChapter>,
    /** Remote progress snapshot from `/api/me`, if any. */
    val positionMs: Long = 0,
    val finished: Boolean = false,
    val progressUpdatedAt: Long = 0,
) {
    val id: String
        get() = if (episodeId != null) absEpisodeId(serverUrl, itemId, episodeId) else absBookId(serverUrl, itemId)
    val parentId: String?
        get() = episodeId?.let { absBookId(serverUrl, itemId) }
    val downloadKey: String
        get() = absDownloadKey(itemId, episodeId)
}

/** One downloaded audio file of an Audiobookshelf book with its exact duration and size. */
@Serializable
data class AbsDownloadedPart(
    val path: String,
    val durationMs: Long,
    val sizeBytes: Long = 0L,
)

/** Download state for one Audiobookshelf book on this device. */
sealed interface AbsDownload {
    data object Waiting : AbsDownload
    data class Running(val downloadedBytes: Long, val totalBytes: Long) : AbsDownload
    data class Paused(val fraction: Float = 0f) : AbsDownload
    data class Done(val parts: List<AbsDownloadedPart>) : AbsDownload {
        val totalBytes: Long
            get() = parts.sumOf { if (it.sizeBytes > 0L) it.sizeBytes else java.io.File(it.path).length() }
    }
    data class Failed(val message: String) : AbsDownload
}

/** Offline listening session queued until the server is reachable again. */
@Serializable
data class QueuedLocalSession(
    val id: String,
    val itemId: String,
    val episodeId: String? = null,
    val durationMs: Long,
    val currentTimeMs: Long,
    val timeListenedSecs: Long,
    val startTimeMs: Long,
    val startedAtMs: Long,
    val updatedAtMs: Long,
)

/**
 * With [entry] added. A book waits once, at the place it was at last, whichever order places come in.
 * With [onlyWaiting], a book that isn't waiting stays that way.
 */
internal fun List<QueuedLocalSession>.adding(entry: QueuedLocalSession, onlyWaiting: Boolean = false): List<QueuedLocalSession> {
    val at = indexOfLast { it.itemId == entry.itemId && it.episodeId == entry.episodeId }
    if (at < 0) return if (onlyWaiting) this else this + entry
    val waiting = this[at]
    // Finishing the open book also saves where it stopped, maybe in the same millisecond. The end wins.
    val latest = maxOf(waiting, entry, compareBy({ it.updatedAtMs }, { it.currentTimeMs }))
    val merged = waiting.copy(
        currentTimeMs = latest.currentTimeMs,
        timeListenedSecs = waiting.timeListenedSecs + entry.timeListenedSecs,
        updatedAtMs = latest.updatedAtMs,
        durationMs = if (entry.durationMs > 0L) entry.durationMs else waiting.durationMs,
    )
    return toMutableList().also { it[at] = merged }
}

@Serializable
internal data class CachedAbsSeries(
    val name: String,
    val sequence: String? = null,
)

@Serializable
internal data class CachedAbsChapter(
    val title: String,
    val startMs: Long,
    val endMs: Long,
)

@Serializable
internal data class CachedAbsBook(
    val serverUrl: String,
    val itemId: String,
    val episodeId: String? = null,
    val libraryId: String,
    val title: String,
    val subtitle: String? = null,
    val author: String,
    val narrator: String,
    val series: List<CachedAbsSeries> = emptyList(),
    val description: String? = null,
    val descriptionPlain: String? = null,
    val publishedYear: String? = null,
    val publishedDate: String? = null,
    val publishedAtMs: Long = 0L,
    val publisher: String? = null,
    val language: String? = null,
    val isbn: String? = null,
    val catalogAsin: String? = null,
    val genres: List<String> = emptyList(),
    val tags: List<String> = emptyList(),
    val abridged: Boolean? = null,
    val explicit: Boolean? = null,
    val durationMs: Long = 0L,
    val addedAt: Long = 0L,
    val updatedAt: Long = 0L,
    val sizeBytes: Long = 0L,
    val hasCover: Boolean = false,
    val podcast: Boolean = false,
    val hasEbook: Boolean = false,
    val ebookFormat: String? = null,
    val audioCodec: String? = null,
    val audioBitRate: Int? = null,
    val audioFormat: String? = null,
    val numAudioFiles: Int? = null,
    val audioIno: String? = null,
    val audioFilename: String? = null,
    val chaptersChecked: Boolean = false,
    val chapters: List<CachedAbsChapter> = emptyList(),
    val positionMs: Long = 0L,
    val finished: Boolean = false,
    val progressUpdatedAt: Long = 0L,
) {
    fun toAbsBook(): AbsBook = AbsBook(
        serverUrl = serverUrl,
        itemId = itemId,
        episodeId = episodeId,
        libraryId = libraryId,
        title = title,
        subtitle = subtitle,
        author = author,
        narrator = narrator,
        series = series.map { AbsSeries(it.name, it.sequence) },
        description = description,
        descriptionPlain = descriptionPlain,
        publishedYear = publishedYear,
        publishedDate = publishedDate,
        publishedAtMs = publishedAtMs,
        publisher = publisher,
        language = language,
        isbn = isbn,
        catalogAsin = catalogAsin,
        genres = genres,
        tags = tags,
        abridged = abridged,
        explicit = explicit,
        durationMs = durationMs,
        addedAt = addedAt,
        updatedAt = updatedAt,
        sizeBytes = sizeBytes,
        hasCover = hasCover,
        podcast = podcast,
        hasEbook = hasEbook,
        ebookFormat = ebookFormat,
        audioCodec = audioCodec,
        audioBitRate = audioBitRate,
        audioFormat = audioFormat,
        numAudioFiles = numAudioFiles,
        audioIno = audioIno,
        audioFilename = audioFilename,
        chaptersChecked = chaptersChecked,
        chapters = chapters.map { AbsChapter(it.title, it.startMs.coerceAtLeast(0L).toULong(), it.endMs.coerceAtLeast(0L).toULong()) },
        positionMs = positionMs,
        finished = finished,
        progressUpdatedAt = progressUpdatedAt,
    )
}

internal fun AbsBook.toCached(): CachedAbsBook = CachedAbsBook(
    serverUrl = serverUrl,
    itemId = itemId,
    episodeId = episodeId,
    libraryId = libraryId,
    title = title,
    subtitle = subtitle,
    author = author,
    narrator = narrator,
    series = series.map { CachedAbsSeries(it.name, it.sequence) },
    description = description,
    descriptionPlain = descriptionPlain,
    publishedYear = publishedYear,
    publishedDate = publishedDate,
    publishedAtMs = publishedAtMs,
    publisher = publisher,
    language = language,
    isbn = isbn,
    catalogAsin = catalogAsin,
    genres = genres,
    tags = tags,
    abridged = abridged,
    explicit = explicit,
    durationMs = durationMs,
    addedAt = addedAt,
    updatedAt = updatedAt,
    sizeBytes = sizeBytes,
    hasCover = hasCover,
    podcast = podcast,
    hasEbook = hasEbook,
    ebookFormat = ebookFormat,
    audioCodec = audioCodec,
    audioBitRate = audioBitRate,
    audioFormat = audioFormat,
    numAudioFiles = numAudioFiles,
    audioIno = audioIno,
    audioFilename = audioFilename,
    chaptersChecked = chaptersChecked,
    chapters = chapters.map { CachedAbsChapter(it.title, it.startMs.toLong(), it.endMs.toLong()) },
    positionMs = positionMs,
    finished = finished,
    progressUpdatedAt = progressUpdatedAt,
)

@Serializable
internal data class CachedAbsBookmark(
    val itemId: String,
    val timeMs: Long,
    val title: String,
    val createdAtMs: Long,
) {
    fun toBridge(): AbsBookmark = AbsBookmark(
        itemId = itemId,
        timeMs = timeMs.coerceAtLeast(0L).toULong(),
        title = title,
        createdAtMs = createdAtMs,
    )
}

internal fun AbsBookmark.toCached(): CachedAbsBookmark = CachedAbsBookmark(
    itemId = itemId,
    timeMs = timeMs.toLong(),
    title = title,
    createdAtMs = createdAtMs,
)

/** How close to its end the server takes a book as finished. */
private const val END_MS = 10_000L

/** With a place kept here. A finished book heard again is in progress again, unless this is its end. */
internal fun AbsBook.keptAt(positionMs: Long, durationMs: Long, now: Long): AbsBook =
    copy(positionMs = positionMs, progressUpdatedAt = now, finished = finished && positionMs >= durationMs - END_MS)

/** With the places and marks [ours] have, for when they aren't synced. A book new here hasn't been started. */
internal fun List<AbsBook>.keepingProgress(ours: List<AbsBook>): List<AbsBook> {
    val here = ours.associateBy { it.id }
    return map { book ->
        val own = here[book.id]
        book.copy(
            positionMs = own?.positionMs ?: 0L,
            finished = own?.finished ?: false,
            progressUpdatedAt = own?.progressUpdatedAt ?: 0L,
        )
    }
}

/** The server's progress in a podcast's episodes, by episode. None while it isn't synced: it may be someone else's. */
internal fun List<AbsMediaProgress>.inEpisodesOf(itemId: String, synced: Boolean): Map<String, AbsMediaProgress> =
    if (!synced) emptyMap() else filter { it.itemId == itemId && it.episodeId != null }.associateBy { it.episodeId!! }

/** Without the bookmark at [timeMs] in [itemId]. */
internal fun Map<String, List<AbsBookmark>>.without(itemId: String, timeMs: Long): Map<String, List<AbsBookmark>> =
    mapValues { (id, marks) -> if (id == itemId) marks.filterNot { it.timeMs.toLong() == timeMs } else marks }
