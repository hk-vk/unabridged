package io.github.hkvk.unabridged.audible

import android.net.Uri
import android.os.SystemClock
import androidx.media3.common.C
import androidx.media3.common.PlaybackException
import androidx.media3.common.util.UnstableApi
import androidx.media3.datasource.BaseDataSource
import androidx.media3.datasource.DataSource
import androidx.media3.datasource.DataSourceException
import androidx.media3.datasource.DataSpec
import androidx.media3.datasource.TransferListener
import io.github.hkvk.unabridged.audible.bridge.BookStream
import java.io.File
import java.io.IOException
import java.io.InterruptedIOException
import kotlinx.coroutines.runBlocking

private const val READ_BYTES = 256 * 1024

/** Shorter waits for Audible aren't worth a line in the log. */
private const val LOG_WAIT_MS = 50

/** Opens Audible books from [file] or else from [stream] with [read], and everything else as [others] does. */
@UnstableApi
internal fun bookSources(
    others: DataSource.Factory,
    file: (asin: String) -> File?,
    stream: suspend (asin: String) -> BookStream,
    read: suspend BookStream.(offset: ULong, length: UInt) -> ByteArray,
) = DataSource.Factory { BookSource(others.createDataSource(), file, StreamSource(stream, read)) }

@UnstableApi
private class BookSource(
    private val others: DataSource,
    private val file: (asin: String) -> File?,
    private val streamed: DataSource,
) : DataSource {
    private var source = others

    override fun open(spec: DataSpec): Long {
        val book = if (spec.uri.scheme == SCHEME) file(spec.uri.schemeSpecificPart) else null
        source = if (spec.uri.scheme == SCHEME && book == null) streamed else others
        return source.open(if (book == null) spec else spec.withUri(Uri.fromFile(book)))
    }

    override fun read(buffer: ByteArray, offset: Int, length: Int) = source.read(buffer, offset, length)

    override fun getUri(): Uri? = source.uri

    override fun close() = source.close()

    override fun addTransferListener(listener: TransferListener) {
        others.addTransferListener(listener)
        streamed.addTransferListener(listener)
    }
}

/** Reads a book from Audible. An [AudibleException] is the cause of what it throws. */
@UnstableApi
private class StreamSource(
    private val stream: suspend (asin: String) -> BookStream,
    private val read: suspend BookStream.(offset: ULong, length: UInt) -> ByteArray,
) : BaseDataSource(true) {
    private var opened: DataSpec? = null
    private var book: BookStream? = null
    private var position = 0L
    private var left = 0L
    private var fetched = ByteArray(0)
    private var used = 0

    override fun open(spec: DataSpec): Long {
        transferInitializing(spec)
        val book = waitFor { stream(spec.uri.schemeSpecificPart) }
        val size = book.size().toLong()
        if (spec.position > size) throw DataSourceException(PlaybackException.ERROR_CODE_IO_READ_POSITION_OUT_OF_RANGE)
        this.book = book
        opened = spec
        position = spec.position
        left = size - position
        if (spec.length != C.LENGTH_UNSET.toLong()) left = minOf(left, spec.length)
        transferStarted(spec)
        return left
    }

    override fun read(buffer: ByteArray, offset: Int, length: Int): Int {
        if (length == 0) return 0
        if (left == 0L) return C.RESULT_END_OF_INPUT
        if (used == fetched.size) {
            val book = book ?: return C.RESULT_END_OF_INPUT
            fetched = fetch(book)
            used = 0
            if (fetched.isEmpty()) throw IOException("the book ended early")
        }
        val count = minOf(length, fetched.size - used)
        fetched.copyInto(buffer, offset, used, used + count)
        used += count
        position += count
        left -= count
        bytesTransferred(count)
        return count
    }

    private fun fetch(book: BookStream): ByteArray {
        val asked = SystemClock.elapsedRealtime()
        val bytes = waitFor { bridged { read(book, position.toULong(), minOf(left, READ_BYTES.toLong()).toUInt()) } }
        val waited = SystemClock.elapsedRealtime() - asked
        if (waited >= LOG_WAIT_MS) logStream("read: $waited ms for ${bytes.size / 1000} KB, ${book.cost().traffic()}")
        return bytes
    }

    override fun getUri(): Uri? = opened?.uri

    override fun close() {
        if (opened != null) transferEnded()
        opened = null
        book = null
        fetched = ByteArray(0)
        used = 0
    }

    /** The player reads on a thread of its own, and interrupts it when it no longer wants the answer. */
    private fun <T> waitFor(work: suspend () -> T): T = try {
        runBlocking { work() }
    } catch (error: AudibleException) {
        throw IOException(error)
    } catch (_: InterruptedException) {
        throw InterruptedIOException()
    }
}
