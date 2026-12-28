package io.github.hkvk.unabridged.audible

import android.net.Uri
import androidx.media3.common.util.UnstableApi
import androidx.media3.datasource.DataSource
import androidx.media3.datasource.ResolvingDataSource
import java.io.File
import java.io.FileNotFoundException
import kotlinx.serialization.Serializable

private const val SCHEME = "audible"

/**
 * What a player needs for a book. [uri] stays the same whether or not the book
 * is on the phone, and plays through [Audible.dataSources].
 */
data class Playable(val uri: String, val lengthMs: Long, val chapters: List<AudibleChapter>)

/** Chapters cover the whole book without gaps. */
@Serializable
data class AudibleChapter(val title: String, val startMs: Long, val lengthMs: Long)

internal fun uriOf(asin: String) = "$SCHEME:$asin"

/** Opens Audible books from [file], and everything else as [others] does. */
@UnstableApi
internal fun bookSources(others: DataSource.Factory, file: (asin: String) -> File?): DataSource.Factory =
    ResolvingDataSource.Factory(others) { spec ->
        if (spec.uri.scheme != SCHEME) return@Factory spec
        val book = file(spec.uri.schemeSpecificPart)?.takeIf(File::exists)
            ?: throw FileNotFoundException("this book isn't on the phone")
        spec.withUri(Uri.fromFile(book))
    }
