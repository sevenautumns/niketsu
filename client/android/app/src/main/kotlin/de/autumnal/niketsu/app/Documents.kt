package de.autumnal.niketsu.app

import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.storage.StorageManager
import android.provider.DocumentsContract
import android.provider.DocumentsContract.Document
import android.util.Log
import de.autumnal.niketsu.Scan
import de.autumnal.niketsu.VideoFile
import de.autumnal.niketsu.Videos
import de.autumnal.niketsu.ui.Folder
import java.time.Instant
import java.util.concurrent.ConcurrentHashMap

private const val TAG = "niketsu"

/** The storage of the device and its cards, which names a document by its path. */
private const val STORAGE = "com.android.externalstorage.documents"

/**
 * The library of a phone: the folders its user has let the app into, each the
 * URI of a document tree. Nothing here throws, as the bindings want it: a
 * folder on a card that was taken out holds nothing.
 */
internal class Documents(private val context: Context) : Videos {
    private val resolver = context.contentResolver

    /**
     * The folders that were asked for their name, also those that did not
     * answer: asking takes a while. A scan has them asked again.
     */
    private val known = ConcurrentHashMap<String, Folder>()

    /** Keeps what the user let the app into over a restart. */
    fun keep(tree: Uri) = quietly(Unit) {
        resolver.takePersistableUriPermission(tree, Intent.FLAG_GRANT_READ_URI_PERMISSION)
    }

    fun letGo(tree: Uri) = quietly(Unit) {
        resolver.releasePersistableUriPermission(tree, Intent.FLAG_GRANT_READ_URI_PERMISSION)
    }

    override fun scan(folders: List<String>, scan: Scan): List<VideoFile> {
        known.clear()
        val found = mutableListOf<VideoFile>()
        // the tree a folder is in, and its name there
        val left = ArrayDeque<Pair<Uri, String>>()
        for (folder in folders) quietly(Unit) {
            val tree = Uri.parse(folder)
            left += tree to DocumentsContract.getTreeDocumentId(tree)
        }
        var listed = 0
        while (left.isNotEmpty() && !scan.stopped()) {
            val (tree, inside) = left.removeLast()
            quietly(Unit) { list(tree, inside, { left += tree to it }, found::add) }
            listed++
            scan.progress(listed.toUInt(), (listed + left.size).toUInt())
        }
        return found
    }

    /** Says what lies in the folder [id] of [tree]. */
    private fun list(tree: Uri, id: String, folder: (String) -> Unit, file: (VideoFile) -> Unit) {
        val children = DocumentsContract.buildChildDocumentsUriUsingTree(tree, id)
        val columns = arrayOf(
            Document.COLUMN_DOCUMENT_ID,
            Document.COLUMN_DISPLAY_NAME,
            Document.COLUMN_MIME_TYPE,
            Document.COLUMN_LAST_MODIFIED,
        )
        resolver.query(children, columns, null, null, null)?.use { rows ->
            while (rows.moveToNext()) {
                val child = rows.getString(0) ?: continue
                if (rows.getString(2) == Document.MIME_TYPE_DIR) {
                    folder(child)
                    continue
                }
                val name = rows.getString(1) ?: continue
                val uri = DocumentsContract.buildDocumentUriUsingTree(tree, child).toString()
                val modified = if (rows.isNull(3)) null else Instant.ofEpochMilli(rows.getLong(3))
                file(VideoFile(name, uri, modified))
            }
        }
    }

    override fun open(uri: String): Int? = quietly(null) {
        resolver.openFileDescriptor(Uri.parse(uri), "r")?.detachFd()
    }

    /** The library folder [uri] as its user knows it. */
    fun folder(uri: String): Folder =
        known.getOrPut(uri) { quietly(null) { named(uri) } ?: Folder(uri, tail(uri), null) }

    private fun named(uri: String): Folder? {
        val tree = Uri.parse(uri)
        val id = DocumentsContract.getTreeDocumentId(tree)
        val document = DocumentsContract.buildDocumentUriUsingTree(tree, id)
        val columns = arrayOf(Document.COLUMN_DISPLAY_NAME)
        val name = resolver.query(document, columns, null, null, null)?.use { rows ->
            if (rows.moveToFirst()) rows.getString(0) else null
        }
        return name?.let { Folder(uri, it, if (tree.authority == STORAGE) place(id) else null) }
    }

    /** The folder that holds the one called [id], which is `volume:path`. */
    private fun place(id: String): String? {
        val volume = id.substringBefore(':')
        val volumes = context.getSystemService(StorageManager::class.java).storageVolumes
        val on = volumes.find { if (volume == "primary") it.isPrimary else it.uuid == volume }
        val above = id.substringAfter(':').substringBeforeLast('/', "")
        val parts = listOfNotNull(on?.getDescription(context), above.ifEmpty { null })
        return parts.joinToString("/").ifEmpty { null }
    }

    /** What the URI itself says of the name, for a folder that is not there now. */
    private fun tail(uri: String) =
        Uri.parse(uri).lastPathSegment.orEmpty().substringAfterLast('/').substringAfterLast(':')

    /** [otherwise] where the system or an app that has documents throws. */
    private fun <T> quietly(otherwise: T, ask: () -> T): T = try {
        ask()
    } catch (failed: Exception) {
        Log.w(TAG, failed)
        otherwise
    }
}
