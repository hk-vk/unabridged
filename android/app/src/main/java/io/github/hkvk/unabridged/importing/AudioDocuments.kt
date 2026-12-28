package io.github.hkvk.unabridged.importing

import android.content.ContentResolver
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.provider.DocumentsContract
import android.provider.DocumentsContract.Document
import android.provider.OpenableColumns

/** A file the listener picked, or one found in a folder they picked. */
class AudioDocument(val uri: Uri, val name: String, val size: Long, val folder: String)

private val audioExtensions =
    setOf("m4b", "m4a", "mp4", "mp3", "aac", "ogg", "oga", "opus", "flac", "wav", "mka", "webm", "amr", "3gp")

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

    fun inFolder(tree: Uri): List<AudioDocument> {
        keepAccess(tree)
        return walk(tree, DocumentsContract.getTreeDocumentId(tree))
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
                    type.startsWith("audio/") || name.substringAfterLast('.').lowercase() in audioExtensions ->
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
