package io.github.hkvk.unabridged.audiobookshelf

import android.net.Uri
import androidx.media3.common.util.UnstableApi
import androidx.media3.datasource.DataSource
import androidx.media3.datasource.DataSpec
import androidx.media3.datasource.TransferListener

/**
 * Adds the Audiobookshelf Bearer token to Media3 HTTP requests that target
 * the listener's configured server origin. All other URIs pass through untouched.
 */
@UnstableApi
class AbsDataSourceFactory(
    private val upstream: DataSource.Factory,
    private val authHeader: (String) -> Pair<String, String>?,
) : DataSource.Factory {
    override fun createDataSource(): DataSource = AbsDataSource(upstream.createDataSource(), authHeader)
}

@UnstableApi
private class AbsDataSource(
    private val upstream: DataSource,
    private val authHeader: (String) -> Pair<String, String>?,
) : DataSource {
    override fun addTransferListener(transferListener: TransferListener) = upstream.addTransferListener(transferListener)

    override fun open(dataSpec: DataSpec): Long {
        val header = authHeader(dataSpec.uri.toString())
        val spec = if (header != null) {
            dataSpec.withRequestHeaders(mapOf(header.first to header.second))
        } else {
            dataSpec
        }
        return upstream.open(spec)
    }

    override fun read(buffer: ByteArray, offset: Int, length: Int): Int = upstream.read(buffer, offset, length)
    override fun getUri(): Uri? = upstream.uri
    override fun getResponseHeaders(): Map<String, List<String>> = upstream.responseHeaders
    override fun close() = upstream.close()
}
