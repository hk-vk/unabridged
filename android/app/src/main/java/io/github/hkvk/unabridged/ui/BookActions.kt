package io.github.hkvk.unabridged.ui

import android.net.Uri
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts.OpenDocumentTree
import androidx.activity.result.contract.ActivityResultContracts.OpenMultipleDocuments
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Stable
import androidx.compose.runtime.remember
import io.github.hkvk.unabridged.UnabridgedApp
import io.github.hkvk.unabridged.book.Book

/** Some file managers don't know M4B and call it plain data. */
private val audioTypes = arrayOf("audio/*", "video/mp4", "application/ogg", "application/octet-stream")

/** What a listener can do with books from any page. */
@Stable
class BookActions(
    private val app: UnabridgedApp,
    private val stage: Stage,
    val chooseFiles: () -> Unit,
    val chooseFolder: () -> Unit,
) {
    fun open(book: Book) {
        app.playback.open(book)
        stage.showPlayer()
    }

    fun playOrPause(book: Book) {
        val now = app.playback.now.value
        if (now?.book?.id == book.id && now.playing) return app.playback.pause()
        app.playback.open(book)
        app.playback.play()
    }
}

@Composable
fun rememberBookActions(app: UnabridgedApp, stage: Stage): BookActions {
    val files = rememberLauncherForActivityResult(OpenMultipleDocuments()) { uris: List<Uri> ->
        if (uris.isNotEmpty()) app.importer.addFiles(uris)
    }
    val folder = rememberLauncherForActivityResult(OpenDocumentTree()) { tree ->
        if (tree != null) app.importer.addFolder(tree)
    }
    return remember(app, stage) { BookActions(app, stage, { files.launch(audioTypes) }, { folder.launch(null) }) }
}
