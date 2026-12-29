package io.recollectbeat.player

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.referentialEqualityPolicy
import androidx.compose.runtime.setValue
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.delay
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import java.io.File
import java.io.IOException
import java.nio.file.Files
import java.nio.file.LinkOption
import java.nio.file.NoSuchFileException
import java.nio.file.attribute.BasicFileAttributes
import java.util.concurrent.TimeUnit

internal class LibraryScanStats(val onPublish: () -> Unit = {}) {
    var scans = 0
    var manifests = 0
    var heads = 0
}

internal data class FileStamp(val bytes: Long, val modifiedNs: Long)
internal data class IndexedSong(val song: SongEntry, val files: Map<String, FileStamp?>)

private fun stamp(file: File): FileStamp? = try {
    val attrs = Files.readAttributes(file.toPath(), BasicFileAttributes::class.java, LinkOption.NOFOLLOW_LINKS)
    if (attrs.isRegularFile) FileStamp(attrs.size(), attrs.lastModifiedTime().to(TimeUnit.NANOSECONDS)) else null
} catch (_: NoSuchFileException) {
    null
}

/** One owner for the active storage root. Navigation only reads [library]; it never starts work. */
internal class LibraryIndex(private val stats: LibraryScanStats? = null) {
    var library by mutableStateOf<Library?>(null, referentialEqualityPolicy())
        private set
    private val generation = MutableStateFlow(0L)
    private val dirty = mutableSetOf<File>()
    private val writer = Mutex()
    private var root: File? = null
    private var rows: Map<File, IndexedSong>? = null
    private var warmed: Library? = null

    /** SAF may rewrite in place without changing length or the provider's timestamp. */
    @Synchronized
    fun invalidate(changed: File? = null) {
        if (changed != null) dirty.add(changed)
        generation.value++
    }

    /** Called on IO above the Select/Play switch. Coalesce bursts of document-provider writes. */
    suspend fun watch(directory: File, cacheDir: File, prewarm: suspend (Library) -> Unit) {
        var first = true
        generation.collectLatest { ticket ->
            if (!first) delay(150)
            first = false
            val verified = refresh(directory, cacheDir, ticket) ?: return@collectLatest
            if (verified !== warmed) {
                prewarm(verified)
                warmed = verified
            }
        }
    }

    /** Single writer, including the disk commit. An invalidation during a scan supersedes it. */
    suspend fun refresh(
        directory: File,
        cacheDir: File,
        ticket: Long = generation.value,
    ): Library? = writer.withLock {
        val context = currentCoroutineContext()
        val forced = synchronized(this) {
            if (ticket != generation.value) return null
            if (root != directory) {
                root = directory
                library = null
                rows = null
                warmed = null
            }
            dirty.toSet()
        }
        val disk = SongIndexFile(cacheDir, directory)
        if (rows == null) {
            disk.load()?.let { saved ->
                val snapshot = buildLibrary(directory, saved.values.map { it.song })
                context.ensureActive()
                synchronized(this) {
                    if (ticket != generation.value) return null
                    rows = saved
                    library = snapshot
                }
                stats?.onPublish?.invoke()
            }
        }
        val previous = rows.orEmpty()
        val next = LinkedHashMap<File, IndexedSong>()
        stats?.let { it.scans++ }
        val entries = try {
            scanEntries(directory) { dir ->
                context.ensureActive()
                val old = previous[dir]
                if (old != null && dir !in forced && dir.parentFile?.let(forced::contains) != true &&
                    old.files.all { (name, signature) ->
                        val file = File(dir, name)
                        file !in forced && stamp(file) == signature
                    }
                ) {
                    next[dir] = old
                    old.song
                } else {
                    val files = mutableMapOf<String, FileStamp?>()
                    val parsed = parseEntry(dir, stats) { file ->
                        val signature = stamp(file)
                        files[file.name] = signature
                        signature != null
                    } ?: return@scanEntries null
                    val song = if (parsed.coverFile == null) parsed else parsed.copy(coverRevision = System.nanoTime())
                    next[dir] = IndexedSong(song, files)
                    song
                }
            }
        } catch (_: IOException) {
            // A temporarily inaccessible volume is not an empty library.
            context.ensureActive()
            synchronized(this) {
                if (ticket == generation.value && library == null) library = Library(emptyList(), emptyList())
            }
            return null
        }
        val changed = rows == null || next.size != previous.size || next.any { (dir, row) -> previous[dir] !== row }
        val snapshot = if (changed) buildLibrary(directory, entries) else null
        context.ensureActive()
        synchronized(this) {
            if (ticket != generation.value) return null
            dirty.clear()
            if (snapshot != null) {
                rows = next
                library = snapshot
            }
        }
        if (changed) {
            stats?.onPublish?.invoke()
            disk.save(next.values)
        }
        library
    }
}

internal val songIndex = LibraryIndex()
