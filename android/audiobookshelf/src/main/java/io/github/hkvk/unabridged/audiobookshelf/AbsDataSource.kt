package io.github.hkvk.unabridged.audiobookshelf

import android.net.Uri
import androidx.media3.common.util.UnstableApi
import androidx.media3.datasource.DataSource
import androidx.media3.datasource.DataSpec
import androidx.media3.datasource.HttpDataSource
import androidx.media3.datasource.TransferListener
import java.io.IOException

/**
 * Adds the Audiobookshelf Bearer token to Media3 HTTP requests that target
 * the listener's configured server origin, merges headers instead of replacing
 * them, enforces the per-origin cleartext HTTP guard (refusing plain `http://`
 * to any host other than the configured server), and refreshes the exact
 * failed token once on HTTP 401.
 */
@UnstableApi
class AbsDataSourceFactory(
    private val upstream: DataSource.Factory,
    private val authHeader: (String) -> Pair<String, String>?,
    private val onUnauthorized: (String, String) -> Pair<String, String>? = { _, _ -> null },
    private val allowCleartext: (String) -> Boolean = { false },
) : DataSource.Factory {
    override fun createDataSource(): DataSource =
        AbsDataSource(upstream.createDataSource(), authHeader, onUnauthorized, allowCleartext)
}

@UnstableApi
private class AbsDataSource(
    private val upstream: DataSource,
    private val authHeader: (String) -> Pair<String, String>?,
    private val onUnauthorized: (String, String) -> Pair<String, String>?,
    private val allowCleartext: (String) -> Boolean,
) : DataSource {
    override fun addTransferListener(transferListener: TransferListener) =
        upstream.addTransferListener(transferListener)

    private fun checkScheme(uri: Uri?) {
        if (uri?.scheme.equals("http", ignoreCase = true) && !allowCleartext(uri.toString())) {
            throw IOException("Refused unencrypted HTTP stream to ${uri?.host ?: "unknown host"}")
        }
    }

    override fun open(dataSpec: DataSpec): Long {
        checkScheme(dataSpec.uri)
        val url = dataSpec.uri.toString()
        val header = authHeader(url)
        val spec = if (header != null) {
            dataSpec.withRequestHeaders(dataSpec.httpRequestHeaders + mapOf(header.first to header.second))
        } else {
            dataSpec
        }
        val length = try {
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
        // Also verify post-redirect URI so http:// -> http:// redirects can't escape to another host.
        val resolved = upstream.uri
        if (resolved != null && resolved.scheme.equals("http", ignoreCase = true) && !allowCleartext(resolved.toString())) {
            upstream.close()
            throw IOException("Refused unencrypted redirect to ${resolved.host ?: "unknown host"}")
        }
        return length
    }

    override fun read(buffer: ByteArray, offset: Int, length: Int): Int = upstream.read(buffer, offset, length)
    override fun getUri(): Uri? = upstream.uri
    override fun getResponseHeaders(): Map<String, List<String>> = upstream.responseHeaders
    override fun close() = upstream.close()
}
