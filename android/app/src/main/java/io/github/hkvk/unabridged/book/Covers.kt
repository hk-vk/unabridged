package io.github.hkvk.unabridged.book

import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Canvas
import android.graphics.Color as AndroidColor
import android.graphics.Paint
import android.graphics.Rect
import android.net.Uri
import android.text.StaticLayout
import android.text.TextPaint
import android.util.LruCache
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.toArgb
import androidx.core.content.res.ResourcesCompat
import androidx.core.graphics.createBitmap
import androidx.core.graphics.scale
import androidx.core.graphics.withTranslation
import androidx.core.net.toUri
import io.github.hkvk.unabridged.R
import io.github.hkvk.unabridged.theme.dominantColor
import java.io.ByteArrayOutputStream
import java.io.File
import java.util.concurrent.ConcurrentHashMap
import kotlin.math.max
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

private const val COVER_PX = 1080
private const val CACHE_BYTES = 24 * 1024 * 1024

/** Cover pictures, kept as square JPEGs beside the library. */
class Covers(
    private val context: Context,
    /** Finds the cover of a book that isn't on this phone, by its ID. */
    private val fetch: suspend (String) -> File?,
) {
    private val directory = File(context.filesDir, "covers").apply { mkdirs() }

    private val colors = ConcurrentHashMap<String, Int>()

    private val cache = object : LruCache<String, ImageBitmap>(CACHE_BYTES) {
        override fun sizeOf(key: String, value: ImageBitmap) = value.width * value.height * 4
    }

    fun uri(id: String): Uri = file(id).toUri()

    /** Saves [artwork], or a plain cover with the title on it, and returns its characteristic colour. */
    fun save(id: String, artwork: ByteArray?, title: String, author: String): Int {
        val cover = artwork?.let { BitmapFactory.decodeByteArray(it, 0, it.size) }?.let(::squared)
            ?: titleCover(id, title, author)
        file(id).outputStream().use { cover.compress(Bitmap.CompressFormat.JPEG, 90, it) }
        letGo(id)
        return colorOf(cover)
    }

    private fun colorOf(cover: Bitmap): Int {
        val sample = cover.scale(64, 64)
        val pixels = IntArray(64 * 64).also { sample.getPixels(it, 0, 64, 0, 0, 64, 64) }
        return (dominantColor(pixels) ?: Color.Gray).toArgb()
    }

    /** The characteristic colour of a cover that has no saved one. */
    suspend fun color(id: String): Int? = colors[id] ?: withContext(Dispatchers.IO) {
        picture(id)?.let { decode(it, 64) }?.let(::colorOf)?.also { colors[id] = it }
    }

    /** The characteristic colour if [color] has already found it. */
    fun knownColor(id: String): Int? = colors[id]

    /** Saves a fetched cover for the media controls, which can't ask for one, and returns its characteristic colour. */
    suspend fun keep(id: String, fetch: suspend () -> File?): Int = withContext(Dispatchers.IO) {
        if (!file(id).exists()) fetch()?.copyTo(file(id), overwrite = true)
        color(id) ?: Color.Gray.toArgb()
    }

    fun delete(id: String) {
        file(id).delete()
        letGo(id)
    }

    /** Frees the pictures that aren't on the screen. */
    fun freeMemory() = cache.evictAll()

    private fun letGo(id: String) {
        colors.remove(id)
        cache.snapshot().keys.filter { it.startsWith("$id/") }.forEach(cache::remove)
    }

    /** The cover at about [px] wide, or null when its file is gone. */
    suspend fun load(id: String, px: Int): ImageBitmap? = cached("$id/$px") { picture(id)?.let { decode(it, px) } }

    /** The cover blurred until only its colours are left. */
    suspend fun ambient(id: String): ImageBitmap? = cached("$id/ambient") { picture(id)?.let { decode(it, 48) }?.let(::blurredColors) }

    fun cachedCover(id: String, px: Int): ImageBitmap? = cache["$id/$px"]

    /** A small JPEG for system surfaces that can't read the app's files. */
    fun thumbnail(id: String): ByteArray? = decode(file(id), 320)?.let { cover ->
        ByteArrayOutputStream().also { cover.compress(Bitmap.CompressFormat.JPEG, 85, it) }.toByteArray()
    }

    private suspend fun cached(key: String, make: suspend () -> Bitmap?): ImageBitmap? =
        cache[key] ?: withContext(Dispatchers.IO) { make()?.asImageBitmap()?.also { cache.put(key, it) } }

    private fun file(id: String) = File(directory, "$id.jpg")

    private suspend fun picture(id: String): File? = file(id).takeIf { it.exists() } ?: fetch(id)

    private fun decode(file: File, px: Int): Bitmap? {
        val options = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        BitmapFactory.decodeFile(file.path, options)
        var sample = 1
        while (options.outWidth / (sample * 2) >= px) sample *= 2
        return BitmapFactory.decodeFile(file.path, BitmapFactory.Options().apply { inSampleSize = sample })
    }

    /** Art that isn't square sits whole on a blurred, stretched copy of itself. */
    private fun squared(art: Bitmap): Bitmap {
        val side = max(art.width, art.height).coerceAtMost(COVER_PX)
        val fit = side.toFloat() / max(art.width, art.height)
        val width = (art.width * fit).toInt()
        val height = (art.height * fit).toInt()
        val square = createBitmap(side, side)
        val paint = Paint(Paint.FILTER_BITMAP_FLAG)
        Canvas(square).apply {
            if (width != height) drawBitmap(blurredColors(art), null, Rect(0, 0, side, side), paint)
            val left = (side - width) / 2
            val top = (side - height) / 2
            drawBitmap(art, null, Rect(left, top, left + width, top + height), paint)
        }
        return square
    }

    private fun titleCover(id: String, title: String, author: String): Bitmap {
        val hue = id.hashCode().mod(360).toFloat()
        val margin = 96
        val width = COVER_PX - 2 * margin
        val text = TextPaint(Paint.ANTI_ALIAS_FLAG).apply {
            color = AndroidColor.WHITE
            typeface = ResourcesCompat.getFont(context, R.font.literata)
        }
        fun lines(words: String, size: Float, most: Int) =
            StaticLayout.Builder.obtain(words, 0, words.length, TextPaint(text).apply { textSize = size }, width)
                .setMaxLines(most).setEllipsize(android.text.TextUtils.TruncateAt.END).build()

        return createBitmap(COVER_PX, COVER_PX).also { cover ->
            val canvas = Canvas(cover)
            canvas.drawColor(AndroidColor.HSVToColor(floatArrayOf(hue, 0.45f, 0.45f)))
            canvas.withTranslation(margin.toFloat(), margin.toFloat()) { lines(title, 120f, 5).draw(this) }
            val byline = lines(author, 56f, 2)
            canvas.withTranslation(margin.toFloat(), (COVER_PX - margin - byline.height).toFloat()) { byline.draw(this) }
        }
    }
}
