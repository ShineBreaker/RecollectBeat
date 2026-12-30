package io.recollectbeat.player

import android.database.Cursor
import android.database.MatrixCursor
import android.os.CancellationSignal
import android.os.Handler
import android.os.Looper
import android.os.ParcelFileDescriptor
import android.provider.DocumentsContract
import android.provider.DocumentsProvider
import android.webkit.MimeTypeMap
import java.io.File
import java.io.FileNotFoundException

/** Exposes the player's files through Android's system document pickers. */
class UserDataDocumentsProvider : DocumentsProvider() {
    override fun onCreate(): Boolean {
        UserDataStorage.start(requireContext())
        return true
    }

    override fun queryRoots(projection: Array<out String>?): Cursor {
        val appContext = requireContext()
        val root = UserDataStorage.directory(appContext)
        return MatrixCursor(ROOT_COLUMNS).apply {
            newRow().apply {
                add(DocumentsContract.Root.COLUMN_ROOT_ID, ROOT_ID)
                add(DocumentsContract.Root.COLUMN_DOCUMENT_ID, ROOT_ID)
                add(DocumentsContract.Root.COLUMN_TITLE, appContext.getString(R.string.app_name))
                add(DocumentsContract.Root.COLUMN_SUMMARY, appContext.getString(R.string.data_root_summary))
                add(
                    DocumentsContract.Root.COLUMN_FLAGS,
                    DocumentsContract.Root.FLAG_LOCAL_ONLY or
                        DocumentsContract.Root.FLAG_SUPPORTS_CREATE or
                        DocumentsContract.Root.FLAG_SUPPORTS_IS_CHILD,
                )
                add(DocumentsContract.Root.COLUMN_MIME_TYPES, "*/*")
                add(DocumentsContract.Root.COLUMN_AVAILABLE_BYTES, root.usableSpace)
            }
        }
    }

    override fun queryDocument(documentId: String, projection: Array<out String>?): Cursor {
        val file = fileFor(documentId)
        if (!file.exists()) throw FileNotFoundException(documentId)
        return MatrixCursor(DOCUMENT_COLUMNS).apply { addDocumentRow(this, file) }
    }

    override fun queryChildDocuments(
        parentDocumentId: String,
        projection: Array<out String>?,
        sortOrder: String?,
    ): Cursor {
        val parent = fileFor(parentDocumentId)
        if (!parent.isDirectory) throw FileNotFoundException(parentDocumentId)
        val children = parent.listFiles() ?: throw FileNotFoundException(parentDocumentId)
        return MatrixCursor(DOCUMENT_COLUMNS).apply {
            setNotificationUri(requireContext().contentResolver, childrenUri(parentDocumentId))
            children.asSequence()
                .filterNot { parentDocumentId == ROOT_ID && it.name == PROFILE_MARKER }
                .sortedWith(compareBy(String.CASE_INSENSITIVE_ORDER) { it.name })
                .forEach { addDocumentRow(this, it) }
        }
    }

    override fun getDocumentType(documentId: String): String {
        val file = fileFor(documentId)
        if (!file.exists()) throw FileNotFoundException(documentId)
        if (file.isDirectory) return DocumentsContract.Document.MIME_TYPE_DIR
        return MimeTypeMap.getSingleton().getMimeTypeFromExtension(file.extension.lowercase())
            ?: "application/octet-stream"
    }

    override fun openDocument(
        documentId: String,
        mode: String,
        signal: CancellationSignal?,
    ): ParcelFileDescriptor {
        val file = fileFor(documentId)
        if (!file.isFile) throw FileNotFoundException(documentId)
        var flags = when {
            mode.startsWith("rw") || '+' in mode -> ParcelFileDescriptor.MODE_READ_WRITE
            'w' in mode -> ParcelFileDescriptor.MODE_WRITE_ONLY
            else -> ParcelFileDescriptor.MODE_READ_ONLY
        }
        if ('w' in mode) flags = flags or ParcelFileDescriptor.MODE_CREATE
        if ('t' in mode) flags = flags or ParcelFileDescriptor.MODE_TRUNCATE
        if ('a' in mode) flags = flags or ParcelFileDescriptor.MODE_APPEND
        if (flags and ParcelFileDescriptor.MODE_WRITE_ONLY != 0 && isSongDocument(documentId)) {
            return ParcelFileDescriptor.open(file, flags, Handler(Looper.getMainLooper())) {
                songIndex.invalidate(file)
            }
        }
        return ParcelFileDescriptor.open(file, flags)
    }

    override fun createDocument(parentDocumentId: String, mimeType: String, displayName: String): String {
        val parent = fileFor(parentDocumentId)
        if (!parent.isDirectory || !isSafeName(displayName)) throw FileNotFoundException(displayName)
        val file = File(parent, displayName)
        if (file.exists()) throw FileNotFoundException("A document with that name already exists")
        val created = if (mimeType == DocumentsContract.Document.MIME_TYPE_DIR) file.mkdir() else file.createNewFile()
        if (!created) throw FileNotFoundException("Cannot create document")
        if (isSongDocument(documentId(file))) songIndex.invalidate(file)
        notifyParent(parentDocumentId)
        return documentId(file)
    }

    override fun deleteDocument(documentId: String) {
        val file = fileFor(documentId)
        if (documentId == ROOT_ID || !file.deleteRecursively()) {
            throw FileNotFoundException("Cannot delete document")
        }
        if (isSongDocument(documentId)) songIndex.invalidate(file)
        notifyParent(documentId.substringBeforeLast('/'))
    }

    override fun renameDocument(documentId: String, displayName: String): String {
        if (documentId == ROOT_ID || !isSafeName(displayName)) throw FileNotFoundException(displayName)
        val file = fileFor(documentId)
        val parent = file.parentFile ?: throw FileNotFoundException(documentId)
        val target = File(parent, displayName)
        if (!file.exists() || target.exists() || !file.renameTo(target)) {
            throw FileNotFoundException("Cannot rename document")
        }
        if (isSongDocument(documentId) || isSongDocument(documentId(target))) songIndex.invalidate(target)
        notifyParent(documentId.substringBeforeLast('/'))
        return documentId(target)
    }

    private fun isSongDocument(id: String) = id == "$ROOT_ID/songs" || id.startsWith("$ROOT_ID/songs/")

    override fun isChildDocument(parentDocumentId: String, documentId: String): Boolean =
        documentId != parentDocumentId && documentId.startsWith(parentDocumentId + "/")

    private fun fileFor(documentId: String): File {
        val root = UserDataStorage.directory(requireContext()).canonicalFile
        if (documentId == ROOT_ID) return root
        if (!documentId.startsWith(ROOT_ID + "/")) throw FileNotFoundException(documentId)
        val relative = documentId.removePrefix(ROOT_ID + "/")
        if (relative.isBlank() || relative.split('/').any { it.isBlank() || it == "." || it == ".." }) {
            throw FileNotFoundException(documentId)
        }
        val file = File(root, relative).canonicalFile
        if (!file.toPath().startsWith(root.toPath())) throw FileNotFoundException(documentId)
        return file
    }

    private fun addDocumentRow(cursor: MatrixCursor, file: File) {
        val directory = file.isDirectory
        val id = documentId(file)
        val flags = if (id == ROOT_ID) {
            DocumentsContract.Document.FLAG_DIR_SUPPORTS_CREATE
        } else if (directory) {
            DocumentsContract.Document.FLAG_DIR_SUPPORTS_CREATE or
                DocumentsContract.Document.FLAG_SUPPORTS_DELETE or
                DocumentsContract.Document.FLAG_SUPPORTS_RENAME
        } else {
            DocumentsContract.Document.FLAG_SUPPORTS_WRITE or
                DocumentsContract.Document.FLAG_SUPPORTS_DELETE or
                DocumentsContract.Document.FLAG_SUPPORTS_RENAME
        }
        cursor.newRow().apply {
            add(DocumentsContract.Document.COLUMN_DOCUMENT_ID, id)
            add(DocumentsContract.Document.COLUMN_DISPLAY_NAME, if (id == ROOT_ID) requireContext().getString(R.string.app_name) else file.name)
            add(DocumentsContract.Document.COLUMN_MIME_TYPE, mimeType(file))
            add(DocumentsContract.Document.COLUMN_SIZE, if (directory) null else file.length())
            add(DocumentsContract.Document.COLUMN_LAST_MODIFIED, file.lastModified())
            add(DocumentsContract.Document.COLUMN_FLAGS, flags)
        }
    }

    private fun documentId(file: File): String {
        val root = UserDataStorage.directory(requireContext()).canonicalFile
        val canonical = file.canonicalFile
        if (!canonical.toPath().startsWith(root.toPath())) throw FileNotFoundException(file.path)
        if (canonical == root) return ROOT_ID
        return ROOT_ID + "/" + canonical.relativeTo(root).invariantSeparatorsPath
    }

    private fun mimeType(file: File): String {
        if (file.isDirectory) return DocumentsContract.Document.MIME_TYPE_DIR
        return MimeTypeMap.getSingleton().getMimeTypeFromExtension(file.extension.lowercase())
            ?: "application/octet-stream"
    }

    private fun isSafeName(name: String) = name.isNotBlank() && name != "." && name != ".." &&
        name.none { it == '/' || it == '\\' || it.code == 0 }

    private fun childrenUri(parentId: String) =
        DocumentsContract.buildChildDocumentsUri(requireContext().packageName + ".data", parentId)

    private fun notifyParent(parentId: String) {
        requireContext().contentResolver.notifyChange(childrenUri(parentId), null)
    }

    companion object {
        const val ROOT_ID = "recollectbeat_data"
        private const val PROFILE_MARKER = "profileInstalled"
        private val ROOT_COLUMNS = arrayOf(
            DocumentsContract.Root.COLUMN_ROOT_ID,
            DocumentsContract.Root.COLUMN_DOCUMENT_ID,
            DocumentsContract.Root.COLUMN_TITLE,
            DocumentsContract.Root.COLUMN_SUMMARY,
            DocumentsContract.Root.COLUMN_FLAGS,
            DocumentsContract.Root.COLUMN_MIME_TYPES,
            DocumentsContract.Root.COLUMN_AVAILABLE_BYTES,
        )
        private val DOCUMENT_COLUMNS = arrayOf(
            DocumentsContract.Document.COLUMN_DOCUMENT_ID,
            DocumentsContract.Document.COLUMN_DISPLAY_NAME,
            DocumentsContract.Document.COLUMN_MIME_TYPE,
            DocumentsContract.Document.COLUMN_SIZE,
            DocumentsContract.Document.COLUMN_LAST_MODIFIED,
            DocumentsContract.Document.COLUMN_FLAGS,
        )
    }
}
