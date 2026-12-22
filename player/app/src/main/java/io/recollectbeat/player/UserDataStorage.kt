package io.recollectbeat.player

import android.content.Context
import java.io.File
import java.io.IOException
import java.security.MessageDigest
import java.util.concurrent.CompletableFuture

internal data class UserDataLocation(
    val root: File,
    val usesExternalStorage: Boolean,
)

/** Selects the app-specific external files directory and copies existing user files there. */
internal object UserDataStorage {
    // Lives in the external root so a wiped directory is restored from the private copy.
    internal const val READY_MARKER = ".rb-external-ready"
    private const val PROFILE_MARKER = "profileInstalled"

    private val ready = CompletableFuture<UserDataLocation>()
    private var started = false

    @Synchronized
    fun start(context: Context) {
        if (started) return
        started = true
        kotlin.concurrent.thread(name = "RecollectBeat-storage") {
            val location = runCatching {
                prepare(context.filesDir, context.getExternalFilesDir(null))
            }.getOrElse { UserDataLocation(context.filesDir, usesExternalStorage = false) }
            ready.complete(location)
        }
    }

    fun awaitReady(): UserDataLocation = ready.get()

    fun directory(context: Context): File = awaitReady().root

    internal fun prepare(privateRoot: File, externalRoot: File?): UserDataLocation {
        if (externalRoot == null) return UserDataLocation(privateRoot, usesExternalStorage = false)
        val target = try {
            val root = externalRoot.canonicalFile
            if (!root.isDirectory && !root.mkdirs()) {
                throw IOException("cannot create app-specific external directory")
            }
            val probe = File.createTempFile(".rb-access-", ".tmp", root)
            if (!probe.delete()) throw IOException("cannot clear the external storage check file")
            if (!File(root, READY_MARKER).isFile) {
                migrateFiles(privateRoot, root)
                File(root, READY_MARKER).writeText("ready")
            }
            root
        } catch (error: Exception) {
            android.util.Log.e("RecollectBeat", "app-specific external storage unavailable", error)
            return UserDataLocation(privateRoot, usesExternalStorage = false)
        }
        return UserDataLocation(target, usesExternalStorage = true)
    }

    internal fun migrateFiles(source: File, target: File) {
        if (source.canonicalFile == target.canonicalFile) return
        if (!source.isDirectory) return
        val children = source.listFiles() ?: throw IOException("cannot read the previous data directory")
        val userData = children.filterNot { isRootMetadata(it.name) }
        for (child in userData) copyTree(child, File(target, child.name))
    }

    internal fun isRootMetadata(name: String): Boolean =
        name == PROFILE_MARKER || name == READY_MARKER

    private fun copyTree(source: File, target: File) {
        if (source.isDirectory) {
            if (target.exists() && !target.isDirectory) {
                throw IOException("a file already uses the destination directory name")
            }
            if (!target.isDirectory && !target.mkdirs()) {
                throw IOException("cannot create a destination directory")
            }
            val children = source.listFiles() ?: throw IOException("cannot read a data directory")
            for (child in children) copyTree(child, File(target, child.name))
            return
        }
        if (!source.isFile) throw IOException("unsupported data entry")
        if (target.exists()) {
            if (target.isFile && source.length() == target.length() && digest(source).contentEquals(digest(target))) {
                return
            }
            throw IOException("an existing external file differs from the previous data")
        }
        val parent = target.parentFile ?: throw IOException("destination has no parent")
        if (!parent.isDirectory && !parent.mkdirs()) {
            throw IOException("cannot create a destination directory")
        }
        val temporary = File.createTempFile(".rb-migrate-", ".tmp", parent)
        try {
            source.inputStream().use { input -> temporary.outputStream().use { output -> input.copyTo(output) } }
            if (source.length() != temporary.length() || !digest(source).contentEquals(digest(temporary))) {
                throw IOException("copied data did not match the original")
            }
            if (!temporary.renameTo(target)) throw IOException("cannot finish copying a data file")
        } finally {
            temporary.delete()
        }
    }

    private fun digest(file: File): ByteArray {
        val digest = MessageDigest.getInstance("SHA-256")
        file.inputStream().use { input ->
            val buffer = ByteArray(64 * 1024)
            while (true) {
                val count = input.read(buffer)
                if (count < 0) break
                digest.update(buffer, 0, count)
            }
        }
        return digest.digest()
    }
}
