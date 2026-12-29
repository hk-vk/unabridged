package io.github.hkvk.unabridged.readalong.engine

import android.net.Uri
import androidx.media3.common.util.UnstableApi
import androidx.media3.datasource.DataSource
import androidx.media3.datasource.DataSpec
import androidx.media3.datasource.TransferListener
import java.io.IOException

/**
 * Remembers when [sources] couldn't be read. The extractor takes that for the end of the file, and a stretch that never
 * arrived would then count as one where nobody speaks.
 */
@UnstableApi
internal class WatchedSources(private val sources: DataSource.Factory) : DataSource.Factory {
    var failure: IOException? = null

    override fun createDataSource(): DataSource = Watched(sources.createDataSource())

    private inner class Watched(private val source: DataSource) : DataSource {
        override fun open(spec: DataSpec): Long = watched { source.open(spec) }

        override fun read(buffer: ByteArray, offset: Int, length: Int): Int = watched { source.read(buffer, offset, length) }

        override fun getUri(): Uri? = source.uri

        override fun getResponseHeaders(): Map<String, List<String>> = source.responseHeaders

        override fun addTransferListener(listener: TransferListener) = source.addTransferListener(listener)

        override fun close() = source.close()
    }

    private inline fun <T> watched(work: () -> T): T = try {
        work()
    } catch (error: IOException) {
        failure = error
        throw error
    }
}
