package io.github.hkvk.unabridged

import android.app.Application
import android.content.Context
import io.github.hkvk.unabridged.account.AccountWork
import io.github.hkvk.unabridged.audible.Audible
import io.github.hkvk.unabridged.book.Covers
import io.github.hkvk.unabridged.book.JsonFile
import io.github.hkvk.unabridged.book.Library
import io.github.hkvk.unabridged.book.Places
import io.github.hkvk.unabridged.importing.AudioDocuments
import io.github.hkvk.unabridged.importing.AudioFileReader
import io.github.hkvk.unabridged.importing.Importer
import io.github.hkvk.unabridged.playback.Playback
import io.github.hkvk.unabridged.readalong.TimedTextSource
import io.github.hkvk.unabridged.sleepalert.LiveUpdateAccess
import io.github.hkvk.unabridged.sleepalert.SleepAlert
import java.io.File
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.MainScope
import kotlinx.coroutines.launch

/** Builds the parts of the app once and hands them out. */
class UnabridgedApp : Application() {
    val scope = MainScope()
    val settings by lazy { Settings(this) }
    val audible by lazy { Audible.get(this) }
    val accountWork by lazy { AccountWork(audible, scope) }
    val covers by lazy {
        Covers(this) { id -> audible.library.books.value?.find { it.id == id }?.let { audible.library.cover(it) } }
    }

    private val disk = Dispatchers.IO.limitedParallelism(1)
    val library by lazy { Library(JsonFile(File(filesDir, "library.json"), Library.serializer), scope, disk) }
    val places by lazy { Places(JsonFile(File(filesDir, "places.json"), Places.serializer), scope, disk) }
    val importer by lazy { Importer(AudioDocuments(this), AudioFileReader(this), covers, library, scope) }
    val playback by lazy { Playback(this, covers, library, places, settings, scope) }
    val liveUpdates by lazy { LiveUpdateAccess(this) }
    val sleepAlert by lazy { SleepAlert(this, playback, settings) }

    /** Files on the phone come without text. A source that has some, such as Audible, goes here. */
    val timedText = TimedTextSource { null }

    override fun onCreate() {
        super.onCreate()
        sleepAlert.start(scope)
        scope.launch { keepContinueShortcut(this@UnabridgedApp, playback, covers) }
    }

    /** Takes a book off the shelf. Its files stay on the phone. */
    fun remove(bookId: String) {
        library.remove(bookId)
        places.forget(bookId)
        covers.delete(bookId)
    }
}

val Context.app: UnabridgedApp get() = applicationContext as UnabridgedApp
