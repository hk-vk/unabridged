package io.github.hkvk.unabridged

import android.content.Context
import android.content.Intent
import androidx.core.content.pm.ShortcutInfoCompat
import androidx.core.content.pm.ShortcutManagerCompat
import androidx.core.graphics.drawable.IconCompat
import io.github.hkvk.unabridged.book.Book
import io.github.hkvk.unabridged.book.Covers
import io.github.hkvk.unabridged.playback.Playback
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.withContext

private const val ID = "continue"

/** Keeps "Continue" on the app icon's long-press menu pointing at the last book. */
suspend fun keepContinueShortcut(context: Context, playback: Playback, covers: Covers) {
    playback.now.map { it?.book }.distinctUntilChanged().collect { book ->
        withContext(Dispatchers.IO) {
            if (book == null) ShortcutManagerCompat.removeDynamicShortcuts(context, listOf(ID))
            else pushShortcut(context, book, covers)
        }
    }
}

private fun pushShortcut(context: Context, book: Book, covers: Covers) {
    val cover = covers.thumbnailBitmap(book.id)
    try {
        val shortcut = ShortcutInfoCompat.Builder(context, ID)
            .setShortLabel(book.title)
            .setLongLabel("Continue ${book.title}")
            .setIcon(cover?.let(IconCompat::createWithBitmap) ?: IconCompat.createWithResource(context, R.mipmap.ic_launcher))
            .setIntent(Intent(context, MainActivity::class.java).setAction(MainActivity.CONTINUE))
            .build()
        ShortcutManagerCompat.pushDynamicShortcut(context, shortcut)
    } finally {
        cover?.recycle()
    }
}
