package io.recollectbeat.player

import android.content.Context
import java.io.File
import java.io.IOException
import java.util.concurrent.CompletableFuture

internal data class UserDataLocation(
    val root: File,
    val usesExternalStorage: Boolean,
)

/** Selects the app-specific external files directory, falling back to private storage when unavailable. */
internal object UserDataStorage {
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
        return try {
            val root = externalRoot.canonicalFile
            if (!root.isDirectory && !root.mkdirs()) {
                throw IOException("cannot create app-specific external directory")
            }
            val probe = File.createTempFile(".rb-access-", ".tmp", root)
            if (!probe.delete()) throw IOException("cannot clear the external storage check file")
            UserDataLocation(root, usesExternalStorage = true)
        } catch (error: Exception) {
            UserDataLocation(privateRoot, usesExternalStorage = false)
        }
    }
}
