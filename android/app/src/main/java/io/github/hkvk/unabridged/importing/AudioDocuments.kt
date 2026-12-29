package io.github.hkvk.unabridged.importing

import android.content.ContentResolver
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.provider.DocumentsContract
import android.provider.DocumentsContract.Document
import android.provider.OpenableColumns
import java.io.IOException

/** A file the listener picked, or one found in a folder they picked. */
class AudioDocument(val uri: Uri, val name: String, val size: Long, val folder: String) {
    val mayListChapters: Boolean get() = name.substringAfterLast('.').lowercase() in chapterFileTypes
    val skip: Skip? get() = Skip.of(name)
}

private val audioExtensions =
    setOf("m4b", "m4a", "mp4", "mp3", "aac", "ogg", "oga", "opus", "flac", "wav", "mka", "webm", "amr", "3gp")

/** The largest file that is looked at for chapters. */
private const val LONGEST_LIST = 16L * 1024 * 1024

/** Files that can't be added are found too, to say why. */
private fun document(name: String) = name.substringAfterLast('.').lowercase().let { it in audioExtensions || it in chapterFileTypes } || Skip.of(name) != null

/** Finds picked audio and keeps the right to read it after a restart. */
class AudioDocuments(context: Context) {
    private val resolver: ContentResolver = context.contentResolver

    fun picked(uris: List<Uri>): List<AudioDocument> = uris.mapNotNull { uri ->
        keepAccess(uri)
        val columns = arrayOf(OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE)
        resolver.query(uri, columns, null, null, null)?.use { cursor ->
            if (cursor.moveToFirst()) {
                AudioDocument(uri, cursor.getString(0).orEmpty(), cursor.getLong(1), folder = "")
            } else {
                null
            }
        }
    }

    /** The audio in a folder and those inside it, with the text files that may list its chapters. */
    fun inFolder(tree: Uri): List<AudioDocument> {
        keepAccess(tree)
        return walk(tree, DocumentsContract.getTreeDocumentId(tree))
    }

    /** Null when it can't be read, or is too long to be a list of chapters. */
    fun text(document: AudioDocument): String? = try {
        if (document.size > LONGEST_LIST) null else resolver.openInputStream(document.uri)?.use { it.readBytes().decodeToString() }
    } catch (_: IOException) {
        null
    }

    private fun walk(tree: Uri, folderId: String): List<AudioDocument> {
        val columns = arrayOf(
            Document.COLUMN_DOCUMENT_ID,
            Document.COLUMN_DISPLAY_NAME,
            Document.COLUMN_MIME_TYPE,
            Document.COLUMN_SIZE,
        )
        val children = DocumentsContract.buildChildDocumentsUriUsingTree(tree, folderId)
        val folders = mutableListOf<String>()
        val files = mutableListOf<AudioDocument>()
        resolver.query(children, columns, null, null, null)?.use { cursor ->
            while (cursor.moveToNext()) {
                val id = cursor.getString(0)
                val name = cursor.getString(1).orEmpty()
                val type = cursor.getString(2).orEmpty()
                when {
                    type == Document.MIME_TYPE_DIR -> folders += id
                    type.startsWith("audio/") || document(name) ->
                        files += AudioDocument(
                            DocumentsContract.buildDocumentUriUsingTree(tree, id), name, cursor.getLong(3), folderId,
                        )
                }
            }
        }
        return files + folders.flatMap { walk(tree, it) }
    }

    private fun keepAccess(uri: Uri) =
        resolver.takePersistableUriPermission(uri, Intent.FLAG_GRANT_READ_URI_PERMISSION)
}
