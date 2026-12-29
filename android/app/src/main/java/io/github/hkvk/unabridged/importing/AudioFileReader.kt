package io.github.hkvk.unabridged.importing

import android.content.Context
import androidx.media3.common.C
import androidx.media3.common.Format
import androidx.media3.common.MediaItem
import androidx.media3.common.MediaMetadata
import androidx.media3.common.Metadata
import androidx.media3.common.MimeTypes
import androidx.media3.exoplayer.source.TrackGroupArray
import androidx.media3.extractor.metadata.Chapter
import androidx.media3.extractor.metadata.id3.TextInformationFrame
import androidx.media3.inspector.MetadataRetriever
import io.github.hkvk.unabridged.playback.audioSources
import java.io.IOException
import kotlinx.coroutines.guava.await

/** Reads tags, cover and chapters with the same code that will play the file. */
class AudioFileReader(private val context: Context) {

    /** Throws [IOException] or [java.util.concurrent.ExecutionException] when it isn't audio we can play. */
    suspend fun read(document: AudioDocument): AudioFile =
        MetadataRetriever.Builder(context, MediaItem.fromUri(document.uri))
            .setMediaSourceFactory(audioSources(context)).build().use { retriever ->
            val format = audioFormat(retriever.retrieveTrackGroups().await())
                ?: throw IOException("No playable audio in ${document.name}")
            val durationUs = retriever.retrieveDurationUs().await()
            if (durationUs == C.TIME_UNSET || durationUs <= 0) throw IOException("No length in ${document.name}")
            describe(document, format, durationUs / 1000)
        }

    private fun audioFormat(groups: TrackGroupArray): Format? =
        (0 until groups.length).map { groups[it].getFormat(0) }.firstOrNull { MimeTypes.isAudio(it.sampleMimeType) }

    private fun describe(document: AudioDocument, format: Format, lengthMs: Long): AudioFile {
        val tags = MediaMetadata.Builder().apply { format.metadata?.let(::populateFromMetadata) }.build()
        val marks = format.metadata?.getEntriesOfType(Chapter::class.java).orEmpty()
            .filterNot { it.isHidden || it.startTimeMs == C.TIME_UNSET }
            .map { ChapterMark(it.title?.value.orEmpty(), it.startTimeMs) }
            .ifEmpty { overDriveMarks(format.metadata) }
        return AudioFile(
            uri = document.uri.toString(),
            name = document.name,
            size = document.size,
            folder = document.folder,
            title = tags.title.clean(),
            album = tags.albumTitle.clean(),
            author = tags.albumArtist.clean().ifEmpty { tags.artist.clean() },
            narrator = tags.composer.clean(),
            disc = tags.discNumber ?: 0,
            track = tags.trackNumber ?: 0,
            lengthMs = lengthMs,
            marks = marks,
            artwork = tags.artworkData,
        )
    }

    private fun CharSequence?.clean() = this?.toString()?.trim().orEmpty()

    private fun overDriveMarks(tags: Metadata?): List<ChapterMark> = tags?.getEntriesOfType(TextInformationFrame::class.java).orEmpty()
        .firstOrNull { it.description == "OverDrive MediaMarkers" }?.values?.firstOrNull()?.let(::overDriveMarks).orEmpty()
}
