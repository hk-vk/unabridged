package io.github.hkvk.unabridged.audiobookshelf

import android.net.Uri
import androidx.media3.common.util.UnstableApi
import androidx.media3.datasource.DataSource
import androidx.media3.datasource.DataSpec
import androidx.media3.datasource.HttpDataSource
import androidx.media3.datasource.TransferListener

/**
 * Adds the Audiobookshelf Bearer token to Media3 HTTP requests that target
 * the listener's configured server origin. Merges headers instead of replacing
 * them, and refreshes the exact failed token once on HTTP 401.
 */
@UnstableApi
class AbsDataSourceFactory(
    private val upstream: DataSource.Factory,
    private val authHeader: (String) -> Pair<String, String>?,
    private val onUnauthorized: (String, String) -> Pair<String, String>? = { _, _ -> null },
) : DataSource.Factory {
    override fun createDataSource(): DataSource =
        AbsDataSource(upstream.createDataSource(), authHeader, onUnauthorized)
}

@UnstableApi
private class AbsDataSource(
    private val upstream: DataSource,
    private val authHeader: (String) -> Pair<String, String>?,
    private val onUnauthorized: (String, String) -> Pair<String, String>?,
) : DataSource {
    override fun addTransferListener(transferListener: TransferListener) =
        upstream.addTransferListener(transferListener)

    override fun open(dataSpec: DataSpec): Long {
        val url = dataSpec.uri.toString()
        val header = authHeader(url)
        val spec = if (header != null) {
            dataSpec.withRequestHeaders(dataSpec.httpRequestHeaders + mapOf(header.first to header.second))
        } else {
            dataSpec
        }
        return try {
            upstream.open(spec)
        } catch (e: HttpDataSource.InvalidResponseCodeException) {
            if (e.responseCode == 401 && header != null) {
                val failedToken = header.second.removePrefix("Bearer ").trim()
                val refreshed = onUnauthorized(url, failedToken) ?: throw e
                upstream.close()
                upstream.open(
                    dataSpec.withRequestHeaders(
                        dataSpec.httpRequestHeaders + mapOf(refreshed.first to refreshed.second),
                    ),
                )
            } else {
                throw e
            }
        }
    }

    override fun read(buffer: ByteArray, offset: Int, length: Int): Int = upstream.read(buffer, offset, length)
    override fun getUri(): Uri? = upstream.uri
    override fun getResponseHeaders(): Map<String, List<String>> = upstream.responseHeaders
    override fun close() = upstream.close()
}
