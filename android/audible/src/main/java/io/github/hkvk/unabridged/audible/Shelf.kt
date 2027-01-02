package io.github.hkvk.unabridged.audible

import android.media.MediaMetadataRetriever
import java.io.File
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import kotlinx.serialization.KSerializer
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.builtins.MapSerializer
import kotlinx.serialization.builtins.serializer
import io.github.hkvk.unabridged.audible.bridge.Account as BridgeAccount
import io.github.hkvk.unabridged.audible.bridge.Contents as BridgeContents

/** One account and everything of its that is on the phone. */
internal class Shelf(val account: BridgeAccount, private val folder: File, streamed: File) {
    val streams = Streams(account, streamed)
    val library = SavedJson(File(folder, "library.json"), ListSerializer(AudibleBook.serializer()))
    val episodes = SavedJson(File(folder, "episodes.json"), ListSerializer(AudibleBook.serializer()))
    val downloads = SavedJson(File(folder, "downloads.json"), Wanted.serializer)
    val places = SavedJson(File(folder, "places.json"), placesSerializer)
    val elsewhere = SavedJson(File(folder, "elsewhere.json"), elsewhereSerializer)
    val marks = SavedJson(File(folder, "marks.json"), marksSerializer)
    val stats = SavedJson(File(folder, "stats.json"), statsSerializer)

    /** Where the Rust library puts finished books, as <asin>.m4b, and what they are made from. */
    val books = File(folder, "books")

    fun file(asin: String) = File(books, "$asin.m4b")

    /** From the phone when it was asked for before, as the chapters of a book don't change. */
    suspend fun contents(asin: String): Contents = withContext(Dispatchers.IO) {
        savedContents(asin).read() ?: keep(asin, bridged { account.contents(asin) })
    }

    /** Whether the finished book file exists on this phone. */
    suspend fun hasFile(asin: String): Boolean = withContext(Dispatchers.IO) { file(asin).exists() }

    /** The length the downloaded file itself gives, or null without one. */
    suspend fun lengthOnPhone(asin: String): Long? = withContext(Dispatchers.IO) {
        val file = file(asin).takeIf(File::exists) ?: return@withContext null
        val reader = MediaMetadataRetriever()
        try {
            reader.setDataSource(file.path)
            reader.extractMetadata(MediaMetadataRetriever.METADATA_KEY_DURATION)?.toLongOrNull()
        } catch (_: RuntimeException) {
            null
        } finally {
            reader.release()
        }
    }

    fun keep(asin: String, contents: BridgeContents): Contents =
        Contents(
            contents.lengthMs.toLong(),
            contents.chapters.map { AudibleChapter(it.title, it.startMs.toLong(), it.lengthMs.toLong()) },
        ).also(savedContents(asin)::write)

    /** What the store said, kept to open offline. */
    fun <T> answer(name: String, serializer: KSerializer<T>) =
        SavedJson(File(folder, "store/$name.json"), Dated.serializer(serializer))

    fun pdf(asin: String) = File(folder, "pdfs/$asin.pdf").also { it.parentFile?.mkdirs() }

    private fun savedContents(asin: String) =
        SavedJson(File(folder, "contents/$asin.json"), Contents.serializer())

    companion object {
        val placesSerializer = MapSerializer(String.serializer(), KeptPlace.serializer())
        val elsewhereSerializer = MapSerializer(String.serializer(), Elsewhere.serializer())
        val marksSerializer = MapSerializer(String.serializer(), Boolean.serializer())
        val statsSerializer = ListSerializer(PendingListening.serializer())
    }
}

@Serializable
internal data class Contents(val lengthMs: Long, val chapters: List<AudibleChapter>)
