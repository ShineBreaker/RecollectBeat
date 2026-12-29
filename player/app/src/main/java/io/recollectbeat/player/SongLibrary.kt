package io.recollectbeat.player

import android.content.Context
import android.net.Uri
import androidx.annotation.StringRes
import androidx.documentfile.provider.DocumentFile
import org.json.JSONObject
import java.io.File
import java.io.IOException
import java.nio.file.Files
import java.nio.file.LinkOption
import java.util.zip.ZipInputStream

/**
 * Song library model and scanning. The package layout is `docs/chart-format.md` §2.6: one
 * directory per song with `song.json` + `notes_*.json` + optional `cover.png`/`audio.ogg`.
 *
 * Difficulty semantics replicate `viewer/www/library.mjs`: availability in DIFFS order, catalog
 * preference h,w,m,b,s, browse cycling per `cycleBrowseDiff`.
 */
internal val DIFFS = listOf("b", "m", "h", "s", "w")
private val PREFERRED_DIFFS = listOf("h", "w", "m", "b", "s")

val DIFF_NAMES = mapOf(
    "b" to "BASIC",
    "m" to "MEDIUM",
    "h" to "HARD",
    "s" to "SPECIAL",
    "w" to "WHITE HARD",
)

data class SongEntry(
    val dir: File,
    val id: String,
    val title: String,
    val artist: String,
    /** Package generation number (arcade taxonomy index). Browsing no longer uses it —
     *  the unified [tags] carry the generation name — but the skill-record bucket
     *  still reads it alongside the tag (see Records.skill). */
    val version: Int,
    /** difficulty key → chart file name inside [dir] */
    val charts: Map<String, String>,
    /** difficulty key → level (null allowed in the format) */
    val levels: Map<String, Int?>,
    val skillCoefficients: Map<String, Int?> = emptyMap(),
    val type4: Map<String, Boolean>,
    val coverFile: File?,
    val hasAudio: Boolean,
    /** Resolved audio file inside [dir] when it exists; the audition source. */
    val audioFile: File? = null,
    /** Song BPM: the package value, else read from a chart head during the scan; null = unknown. */
    val bpm: Double? = null,
    /** Audition start in seconds into the audio (`preview_start`); null = play from the head. */
    val previewStart: Double? = null,
    /** Unified browsing tags (`tags`: generation names, genres, and free-form labels in
     *  one list); empty when the package carries none. */
    val tags: List<String> = emptyList(),
    val coverRevision: Long = 0,
) {
    /** Difficulties present on this song, in DIFFS order (viewer `availableDiffs`). */
    val availableDiffs: List<String>
        get() = DIFFS.filter { charts.containsKey(it) }

    val maxLevel: Int
        get() = availableDiffs.mapNotNull { levels[it] }.maxOrNull() ?: 0

    /** Viewer `preferredDiff`: first available in h,w,m,b,s order. */
    fun preferredDiff(): String? =
        PREFERRED_DIFFS.firstOrNull { charts.containsKey(it) } ?: availableDiffs.firstOrNull()

    /** Viewer `resolveDiff`: honor the request only when the song carries it. */
    fun resolveDiff(requested: String?): String? =
        if (requested != null && charts.containsKey(requested)) requested else preferredDiff()
}

/** Root of the imported library; songs live in per-song subdirectories. */
fun songsDir(context: Context): File = File(UserDataStorage.directory(context), "songs")

/** Folder shown for packages that live directly under the library root (no physical folder). */
const val UNCLASSIFIED_FOLDER = "未分类"

/** One classification folder and its packages. */
data class SongFolder(val name: String, val songs: List<SongEntry>)

/** Scan result: classification folders plus the packages of the root (the unclassified view). */
data class Library(val folders: List<SongFolder>, val rootSongs: List<SongEntry>) {
    val allSongs = rootSongs + folders.flatMap { it.songs }
    val songCount: Int get() = allSongs.size
    internal val byPath = allSongs.associateBy { it.dir.absolutePath }
    internal val folderOf = buildMap<String, String?> {
        rootSongs.forEach { put(it.dir.absolutePath, null) }
        folders.forEach { folder -> folder.songs.forEach { put(it.dir.absolutePath, folder.name) } }
    }
}

/** What a package is filed by when it is imported or the library is organized. */
enum class ClassifyKey(@get:StringRes val labelRes: Int) {
    Tags(R.string.import_classify_tags),
    Artist(R.string.import_classify_artist),
    None(R.string.import_classify_none),
}

/** Folder a package belongs to under [key], or null for the library root. The Tags key
 *  files by the package's first tag (the unified list puts the generation first). */
fun classifyFolder(tags: List<String>, artist: String, key: ClassifyKey): String? =
    when (key) {
        ClassifyKey.Tags -> tags.firstOrNull()?.let(::sanitizeFolderName)
        ClassifyKey.Artist -> sanitizeFolderName(artist)
        ClassifyKey.None -> null
    }

fun classifyFolder(entry: SongEntry, key: ClassifyKey): String? =
    classifyFolder(entry.tags, entry.artist, key)

/**
 * Artist credit → folder name: illegal file-name characters become `_`, the ends are trimmed,
 * and overlong names are cut with a short hash so two long credits cannot collide.
 */
fun sanitizeFolderName(raw: String): String? {
    val cleaned = raw.replace(Regex("[/\\\\:*?\"<>|\\x00-\\x1f]"), "_")
        .trim().trimEnd('.', ' ')
    if (cleaned.isBlank() || cleaned == "." || cleaned == "..") return null
    if (cleaned.length <= 72) return cleaned
    val hash = cleaned.hashCode().toUInt().toString(16).padStart(8, '0').take(6)
    return cleaned.take(65) + "_" + hash
}

/** A name a user may create as a classification folder (the unclassified view is reserved). */
fun isValidFolderName(name: String): Boolean {
    val trimmed = name.trim()
    return trimmed.isNotBlank() && trimmed == name && trimmed != "." && trimmed != ".." &&
        trimmed != UNCLASSIFIED_FOLDER && trimmed != "Unclassified" && trimmed != "未分類" &&
        trimmed.length <= 80 && trimmed.none { it == '/' || it == '\\' || it < ' ' }
}

/** The few manifest fields import and classification need, read leniently from an untrusted `song.json`. */
data class ManifestLite(val tags: List<String>, val artist: String, val title: String = "")

/** The unified `tags` array: trimmed, non-blank, de-duplicated (order kept). */
fun JSONObject.tagList(): List<String> =
    optJSONArray("tags")?.let { array ->
        (0 until array.length()).mapNotNull { array.optString(it).trim().takeIf { tag -> tag.isNotEmpty() } }
            .distinct()
    } ?: emptyList()

fun parseManifestLite(text: String): ManifestLite {
    val json = runCatching { JSONObject(text) }.getOrNull()
        ?: return ManifestLite(emptyList(), "")
    return ManifestLite(
        tags = json.tagList(),
        artist = json.optString("artist", ""),
        title = json.optString("title", "").trim(),
    )
}

/** Where an import puts its packages: by the chosen key, at the root, or in a named folder. */
sealed interface ImportTarget {
    data class Auto(val key: ClassifyKey) : ImportTarget
    data object Root : ImportTarget
    data class Folder(val name: String) : ImportTarget
}

fun resolveImportFolder(target: ImportTarget, lite: ManifestLite): String? =
    when (target) {
        is ImportTarget.Auto -> classifyFolder(lite.tags, lite.artist, target.key)
        ImportTarget.Root -> null
        is ImportTarget.Folder -> target.name.takeIf(::isValidFolderName)
    }

/** Skin root: `atlas.json`/`atlas.png` plus `ui/<name>.png`, imported through SAF. */
fun skinDir(context: Context): File = File(UserDataStorage.directory(context), "skin")

private fun JSONObject.stringMap(key: String): Map<String, String> {
    val obj = optJSONObject(key) ?: return emptyMap()
    return obj.keys().asSequence().associateWith { obj.optString(it) }
        .filterValues { it.isNotBlank() }
}

private fun JSONObject.levelMap(key: String): Map<String, Int?> {
    val obj = optJSONObject(key) ?: return emptyMap()
    return obj.keys().asSequence().associateWith { if (obj.isNull(it)) null else obj.optInt(it) }
}

private fun JSONObject.boolMap(key: String): Map<String, Boolean> {
    val obj = optJSONObject(key) ?: return emptyMap()
    return obj.keys().asSequence().associateWith { obj.optBoolean(it) }
}

private val START_BPM = Regex(""""startbpm"\s*:\s*(-?[0-9]+(?:\.[0-9]+)?)""")

/**
 * `startbpm` from the head of one chart file (the key sits in the first kilobyte), or null.
 * Packages without a `bpm` field get their BPM this way during the scan — 4 KB per package,
 * never a full chart parse.
 */
fun readStartBpm(file: File): Double? = runCatching {
    val buffer = ByteArray(4096)
    file.inputStream().use { input ->
        var read = 0
        while (read < buffer.size) {
            val n = input.read(buffer, read, buffer.size - read)
            if (n <= 0) break
            read += n
        }
        if (read == 0) null else START_BPM.find(String(buffer, 0, read, Charsets.UTF_8))?.groupValues?.getOrNull(1)?.toDoubleOrNull()
    }
}.getOrNull()

internal fun parseEntry(
    dir: File,
    stats: LibraryScanStats? = null,
    isFile: (File) -> Boolean = File::isFile,
): SongEntry? {
    val manifestFile = File(dir, "song.json")
    if (!isFile(manifestFile)) return null
    stats?.let { it.manifests++ }
    val json = runCatching { JSONObject(manifestFile.readText()) }.getOrNull() ?: return null
    val charts = json.stringMap("charts")
    if (charts.isEmpty()) return null
    // Format constraint: chart files must live inside the song directory itself.
    fun validName(name: String) = name.isNotBlank() && name != "." && '/' !in name &&
        ".." !in name && '\u0000' !in name
    if (charts.values.any { !validName(it) || !isFile(File(dir, it)) }) return null
    fun media(key: String) = if (json.isNull(key)) null else json.optString(key)
        .takeIf(::validName)?.let { File(dir, it) }?.takeIf(isFile)
    val coverFile = media("cover")
    val audioFile = media("audio")
    val bpm = if (json.isNull("bpm")) {
        // Older packages carry no BPM: read it from a chart head (HARD first, like the exporter).
        val ordered = listOf("h", "w", "m", "b", "s")
        ordered.firstNotNullOfOrNull { diff ->
            charts[diff]?.let { name ->
                stats?.let { it.heads++ }
                readStartBpm(File(dir, name))
            }
        }
    } else {
        json.optDouble("bpm", Double.NaN).takeIf { it.isFinite() && it > 0.0 }
    }
    val previewStart = if (json.isNull("preview_start")) null
        else json.optDouble("preview_start", Double.NaN).takeIf { it.isFinite() && it >= 0.0 }
    return SongEntry(
        dir = dir,
        id = json.optString("id", ""),
        title = json.optString("title", dir.name),
        artist = json.optString("artist", ""),
        version = json.optInt("version", 0),
        charts = charts,
        levels = json.levelMap("levels"),
        skillCoefficients = json.levelMap("skill_coefficients"),
        type4 = json.boolMap("type4"),
        coverFile = coverFile,
        hasAudio = audioFile != null,
        audioFile = audioFile,
        bpm = bpm,
        previewStart = previewStart,
        tags = json.tagList(),
    )
}

/**
 * Scans the library: a direct child with `song.json` is a root package (the unclassified
 * view); a direct child whose own children are packages is a classification folder. A
 * directory that is itself a package always wins over being a folder, so a song whose
 * directory happens to be named like a classification still scans as a song. A physical
 * folder literally named [UNCLASSIFIED_FOLDER] merges into the root view. Broken packages
 * are skipped. Exactly one folder level is recognized.
 */
fun scanLibrary(root: File): Library = buildLibrary(root, scanEntries(root, strict = false) { parseEntry(it) })

internal fun scanEntries(root: File, strict: Boolean = true, read: (File) -> SongEntry?): List<SongEntry> {
    fun directories(parent: File): List<File> {
        val children = parent.listFiles()
        if (children == null) {
            if (strict && (parent.exists() || parent.parentFile?.isDirectory == false)) {
                throw IOException("Unreadable songs directory")
            }
            return emptyList()
        }
        return children.filter { Files.isDirectory(it.toPath(), LinkOption.NOFOLLOW_LINKS) }
    }

    val songs = ArrayList<SongEntry>()
    for (child in directories(root)) {
        val song = read(child)
        if (song != null) songs += song
        else directories(child).mapNotNullTo(songs, read)
    }
    return songs
}

internal fun buildLibrary(root: File, songs: Collection<SongEntry>): Library {
    val byTitle = compareBy(String.CASE_INSENSITIVE_ORDER, SongEntry::title)
    val grouped = songs.groupBy { song ->
        song.dir.parentFile?.takeUnless { it == root || it.name == UNCLASSIFIED_FOLDER }?.name
    }
    return Library(
        folders = grouped.mapNotNull { (name, entries) -> name?.let { SongFolder(it, entries.sortedWith(byTitle)) } }
            .sortedWith(compareBy(String.CASE_INSENSITIVE_ORDER, SongFolder::name)),
        rootSongs = grouped[null].orEmpty().sortedWith(byTitle),
    )
}

/** Outcome of [organizeLibrary]: packages moved, left where they were, and problems hit. */
data class OrganizeResult(val moved: Int, val stayed: Int, val errors: List<UiText>)

/**
 * Moves one package directory: a rename when the volumes allow it (the private library is a
 * single volume, so this is the normal path), else a verified copy followed by deleting the
 * source. A failed copy deletes the partial target and leaves the source untouched.
 */
private fun moveDirectory(source: File, target: File): Boolean {
    target.parentFile?.mkdirs()
    if (source.renameTo(target)) return true
    val copied = runCatching {
        source.walkTopDown().forEach { file ->
            val relative = file.relativeTo(source)
            val out = if (relative.path.isEmpty()) target else File(target, relative.path)
            if (file.isDirectory) {
                out.mkdirs()
            } else {
                out.parentFile?.mkdirs()
                file.inputStream().use { input -> out.outputStream().use { input.copyTo(it) } }
                if (out.length() != file.length()) throw java.io.IOException("truncated: ${relative.path}")
            }
        }
        true
    }.getOrDefault(false)
    if (!copied) {
        target.deleteRecursively()
        return false
    }
    source.deleteRecursively()
    return true
}

/**
 * Files every root package (the unclassified view) into its classification folder under [key].
 * Packages already inside a folder are left alone; call [movePackage] to refile those.
 * Nothing is overwritten: a name clash is reported and the package stays.
 */
fun organizeLibrary(root: File, key: ClassifyKey): OrganizeResult {
    val library = scanLibrary(root)
    var moved = 0
    var stayed = 0
    val errors = ArrayList<UiText>()
    for (entry in library.rootSongs) {
        val folder = classifyFolder(entry, key)
        if (folder == null) {
            stayed++
            continue
        }
        val folderDir = File(root, folder)
        if (entry.dir.parentFile?.canonicalFile == folderDir.canonicalFile) {
            stayed++
            continue
        }
        val target = File(folderDir, entry.dir.name)
        if (target.exists()) {
            errors += UiText.Res(
                R.string.library_error_organize_target_exists,
                listOf(UiText.Raw(entry.dir.name)),
            )
            stayed++
            continue
        }
        if (moveDirectory(entry.dir, target)) moved++
        else {
            errors += UiText.Res(
                R.string.library_error_organize_move_failed,
                listOf(UiText.Raw(entry.dir.name)),
            )
            stayed++
        }
    }
    return OrganizeResult(moved, stayed, errors)
}

/**
 * Moves one package into [targetFolder] (null = the library root), keeping its directory
 * name. Returns null on success (including already-there), or why it refused.
 */
fun movePackage(root: File, entry: SongEntry, targetFolder: String?): UiText? {
    if (targetFolder != null && !isValidFolderName(targetFolder)) {
        return UiText.Res(
            R.string.library_error_invalid_folder_name,
            listOf(UiText.Raw(targetFolder)),
        )
    }
    val folderDir = targetFolder?.let { File(root, it) } ?: root
    // A cached selection may have been replaced or moved since it was displayed.
    val source = entry.dir.canonicalFile
    if (!source.toPath().startsWith(root.canonicalFile.toPath()) || source == root.canonicalFile ||
        parseEntry(source)?.id != entry.id
    ) return UiText.Res(R.string.library_error_move_failed, listOf(UiText.Raw(entry.dir.name)))
    if (entry.dir.parentFile?.canonicalFile == folderDir.canonicalFile) return null
    val target = File(folderDir, entry.dir.name)
    if (target.exists()) {
        val folder = targetFolder?.let { UiText.Raw(it) }
            ?: UiText.Res(R.string.folder_unclassified)
        return UiText.Res(
            R.string.library_error_target_exists,
            listOf(folder, UiText.Raw(entry.dir.name)),
        )
    }
    return if (moveDirectory(entry.dir, target)) {
        null
    } else {
        UiText.Res(R.string.library_error_move_failed, listOf(UiText.Raw(entry.dir.name)))
    }
}

/** Removes one package without changing score records stored separately by song ID. */
fun deletePackage(root: File, entry: SongEntry): Boolean = try {
    val canonicalRoot = root.canonicalFile
    val canonicalDir = entry.dir.canonicalFile
    canonicalDir != canonicalRoot && canonicalDir.toPath().startsWith(canonicalRoot.toPath()) &&
        parseEntry(canonicalDir)?.id == entry.id && canonicalDir.deleteRecursively()
} catch (_: Exception) {
    false
}

data class ImportResult(
    val songs: Int,
    val files: Int,
    val skipped: Int,
    val errors: List<UiText>,
)

/**
 * Copies one entry and decides success by what actually landed: the destination file must
 * exist afterwards and, when the source size is known, match it. A failed write can also
 * truncate a file that existed before the import; deleting the partial file is strictly
 * better than keeping corrupt chart or audio data (re-importing repairs it).
 * Returns null on success, otherwise the failure description.
 */
private fun copyVerified(
    out: File,
    sourceSize: Long,
    write: (java.io.OutputStream) -> Unit,
): UiText? {
    val failure = runCatching {
        out.outputStream().use(write)
    }.exceptionOrNull()
    if (failure != null) {
        out.delete()
        return failure.message?.let { message -> UiText.Raw(message) }
            ?: UiText.Res(R.string.library_error_write_failed)
    }
    if (!out.isFile) return UiText.Res(R.string.library_error_not_written)
    if (sourceSize >= 0 && out.length() != sourceSize) {
        out.delete()
        return UiText.Res(
            R.string.library_error_incomplete,
            listOf(out.length(), sourceSize),
        )
    }
    return null
}

/** Reads a manifest through SAF, capped: classification only needs the head of the file. */
private fun readManifestLite(context: Context, dir: DocumentFile): ManifestLite {
    val manifest = dir.findFile("song.json") ?: return ManifestLite(emptyList(), "")
    val text = runCatching {
        context.contentResolver.openInputStream(manifest.uri)?.use { input ->
            val buffer = ByteArray(64 * 1024)
            var read = 0
            while (read < buffer.size) {
                val n = input.read(buffer, read, buffer.size - read)
                if (n <= 0) break
                read += n
            }
            String(buffer, 0, read, Charsets.UTF_8)
        }
    }.getOrNull() ?: return ManifestLite(emptyList(), "")
    return parseManifestLite(text)
}

/** Every directory at most [maxDepth] below [root] that directly contains `song.json`. */
private fun collectPackages(root: DocumentFile, maxDepth: Int = 3): List<DocumentFile> {
    if (root.findFile("song.json") != null) return listOf(root)
    if (maxDepth <= 0) return emptyList()
    return root.listFiles()
        .filter { it.isDirectory }
        .flatMap { collectPackages(it, maxDepth - 1) }
}

/**
 * Copies a SAF-picked tree into [dest]: packages are found at any depth up to three levels
 * below the picked root (a single package, a flat container, or an already-classified tree
 * all work), then filed under [target] — by default the classification key. Each package's
 * directory is named after the song title in its `song.json` (falling back to the source
 * directory name), sanitized for the filesystem; a name already used in the destination
 * gets a numeric suffix instead of overwriting an existing package.
 */
fun importTree(
    context: Context,
    tree: Uri,
    dest: File,
    target: ImportTarget = ImportTarget.Auto(ClassifyKey.Tags),
): ImportResult {
    val root = DocumentFile.fromTreeUri(context, tree)
        ?: return ImportResult(0, 0, 0, listOf(UiText.Res(R.string.library_error_open_folder)))
    val packages = collectPackages(root)
    if (packages.isEmpty()) {
        return ImportResult(
            0, 0, 0,
            listOf(UiText.Res(R.string.library_error_song_json_in_folder)),
        )
    }
    var files = 0
    val errors = mutableListOf<UiText>()
    val used = HashSet<String>()
    for (pkgDir in packages) {
        val lite = readManifestLite(context, pkgDir)
        val folder = resolveImportFolder(target, lite)
        val base = importedPackageBaseName(lite.title, pkgDir.name)
        val name = uniquePackageName(dest, folder, base, used)
        val dir = folder?.let { File(dest, it) } ?: dest
        val target1 = File(dir, name)
        target1.mkdirs()
        for (file in pkgDir.listFiles()) {
            if (!file.isFile) continue // packages are flat; nested dirs are not part of the format
            val fileName = file.name ?: continue
            if (fileName.contains('/') || fileName.contains("..")) continue
            val out = File(target1, fileName)
            val problem = copyVerified(out, file.length()) { output ->
                val input = context.contentResolver.openInputStream(file.uri)
                    ?: throw java.io.IOException("cannot open source")
                input.use { it.copyTo(output) }
            }
            if (problem == null) {
                files += 1
            } else {
                errors += UiText.Res(
                    R.string.library_error_file_entry,
                    listOf(UiText.Raw("$name/$fileName"), problem),
                )
            }
        }
    }
    return ImportResult(packages.size, files, 0, errors)
}

/**
 * Imports a zip archive. Every entry ending in `song.json` marks a package root; the flat files
 * beside it (the format forbids nested files inside a package) are extracted into [dest] under a
 * directory named after the song title in `song.json` (falling back to the package's own folder
 * name), filed by [target]. Works for a single package (flat files at the zip root), a whole
 * library, and an archive that wraps everything in extra directories, which is how release packs
 * are shipped. A duplicated name in the destination gets a numeric suffix. [open] is called once
 * per pass, so a reopenable source (a Uri, a file) is needed.
 */
fun importZipStream(
    open: () -> java.io.InputStream?,
    dest: File,
    target: ImportTarget = ImportTarget.Auto(ClassifyKey.Tags),
): ImportResult {
    // Pass 1: collect entry names and the manifests, so package roots are located (and filed)
    // before anything is written.
    val names = ArrayList<String>(512)
    val liteOf = HashMap<String, ManifestLite>()
    val scanError = runCatching {
        open()?.use { input ->
            ZipInputStream(input).use { zip ->
                while (true) {
                    val entry = zip.nextEntry ?: break
                    names += entry.name
                    if (entry.name == "song.json" || entry.name.endsWith("/song.json")) {
                        val root = entry.name.removeSuffix("song.json").trimEnd('/')
                        val bytes = zip.readBytes()
                        liteOf[root] = parseManifestLite(bytes.toString(Charsets.UTF_8))
                    }
                    zip.closeEntry()
                }
            }
        } ?: return ImportResult(0, 0, 0, listOf(UiText.Res(R.string.library_error_open_zip)))
    }.exceptionOrNull()
    if (scanError != null) {
        return ImportResult(
            0, 0, 0,
            listOf(
                UiText.Res(
                    R.string.library_error_read_zip,
                    listOf(UiText.Raw(scanError.message ?: scanError.javaClass.simpleName)),
                ),
            ),
        )
    }

    fun isUnsafe(name: String): Boolean =
        name.startsWith('/') || name.contains("\\") || name.split('/').any { it == ".." }

    val roots = LinkedHashSet<String>()
    for (name in names) {
        if (isUnsafe(name)) continue
        if (name == "song.json") roots += "" else if (name.endsWith("/song.json")) {
            roots += name.removeSuffix("song.json").trimEnd('/')
        }
    }
    if (roots.isEmpty()) {
        return ImportResult(
            0, 0, 0,
            listOf(UiText.Res(R.string.library_error_song_json_in_zip)),
        )
    }

    // Root directory -> destination folder/leaf path; duplicates get a numeric suffix instead
    // of overwriting an existing package.
    val targetOf = HashMap<String, String>(roots.size)
    val used = HashSet<String>(roots.size)
    for (root in roots) {
        val lite = liteOf[root] ?: ManifestLite(emptyList(), "")
        val sourceName = root.substringAfterLast('/').takeIf { it.isNotEmpty() }
        val base = importedPackageBaseName(lite.title, sourceName)
        val folder = resolveImportFolder(target, lite)
        val name = uniquePackageName(dest, folder, base, used)
        targetOf[root] = folder?.let { "$it/$name" } ?: name
    }

    // Pass 2: extract only the flat files that sit directly inside a package root.
    var files = 0
    val errors = mutableListOf<UiText>()
    val copyError = runCatching {
        open()?.use { input ->
            ZipInputStream(input).use { zip ->
                while (true) {
                    val entry = zip.nextEntry ?: break
                    if (entry.isDirectory) {
                        zip.closeEntry()
                        continue
                    }
                    val name = entry.name
                    val fileName = name.substringAfterLast('/')
                    val root = if (name.contains('/')) name.substringBeforeLast('/') else ""
                    val target = targetOf[root]
                    if (target == null || isUnsafe(name) || fileName != name.removePrefix("$root/") ||
                        fileName.contains('/')
                    ) {
                        zip.closeEntry()
                        continue
                    }
                    val out = File(dest, "$target/$fileName")
                    out.parentFile?.mkdirs()
                    val failure = copyVerified(out, entry.size) { output -> zip.copyTo(output) }
                    if (failure == null) {
                        files += 1
                    } else {
                        errors += UiText.Res(
                            R.string.library_error_file_entry,
                            listOf(UiText.Raw(name), failure),
                        )
                    }
                    zip.closeEntry()
                }
            }
        }
    }.exceptionOrNull()
    if (copyError != null) {
        errors += UiText.Res(
            R.string.library_error_read_failed,
            listOf(UiText.Raw(copyError.message ?: copyError.javaClass.simpleName)),
        )
    }
    return ImportResult(roots.size, files, 0, errors)
}

fun importZip(
    context: Context,
    uri: Uri,
    dest: File,
    target: ImportTarget = ImportTarget.Auto(ClassifyKey.Tags),
): ImportResult = importZipStream(
    open = { context.contentResolver.openInputStream(uri) },
    dest = dest,
    target = target,
)

private val UI_IMAGE_EXTS = setOf("png", "jpg", "jpeg", "webp")

/**
 * Maps an archive/lookup name to a path under the skin root, or null when the entry is not part
 * of a skin (the release pack has an extra wrapper directory, so only the tail decides).
 * Accepted: `atlas.png`, `atlas.json`, `assets-manifest.json`, `ui/<name>.{png,jpg,jpeg,webp}`,
 * and `anim/<name>.anim.json` + `anim/textures/<archive>/<name>.png`.
 *
 * `parent == "ui"` is checked BEFORE top-level `atlas.png` so a zip containing `ui/atlas.png`
 * never overwrites the root playfield atlas.
 */
internal fun skinRelativePath(name: String): String? {
    val normalized = name.replace('\\', '/')
    if (normalized.startsWith('/')) return null
    val parts = normalized.split('/').filter { it.isNotEmpty() }
    if (parts.isEmpty() || parts.any { it == ".." || it == "." }) return null
    legacyAudioPath(parts)?.let { return it }
    val file = parts.last()
    val parent = parts.getOrNull(parts.size - 2)
    val anim = parts.lastIndexOf("anim")
    if (anim >= 0) {
        val tail = parts.drop(anim)
        val accepted = when (tail.size) {
            2 -> file.endsWith(".anim.json", ignoreCase = true)
            4 -> tail[1] == "textures" && file.endsWith(".png", ignoreCase = true)
            else -> false
        }
        return if (accepted) tail.joinToString("/") else null
    }
    if (parent == "ui") {
        val ext = file.substringAfterLast('.', "").lowercase()
        return if (ext in UI_IMAGE_EXTS) "ui/$file" else null
    }
    return when (file) {
        "atlas.png", "atlas.json", "assets-manifest.json" -> file
        else -> null
    }
}

/** Result of a skin import: how many files landed, plus per-entry problems. */
data class SkinImport(val files: Int, val errors: List<UiText>)

/**
 * Imports a skin zip stream into [dest]; unknown entries are ignored so a stray file cannot
 * break it. If the archive updates only one half of the `atlas.png`/`atlas.json` pair, the
 * stale unmatched partner from a previous skin is deleted so mismatched pairs cannot linger.
 */
internal fun importSkinZipStream(open: () -> java.io.InputStream?, dest: File): SkinImport {
    var files = 0
    val errors = mutableListOf<UiText>()
    val written = HashSet<String>()
    val copyError = runCatching {
        open()?.use { input ->
            val stage = File(dest, ".legacy-${java.util.UUID.randomUUID()}")
            check(stage.mkdirs())
            try {
                val raw = File(stage, "raw")
                unpackSkin(input, raw)
                val entries = raw.skinFiles().mapNotNull { file ->
                    skinRelativePath(file.relativeTo(raw).path)?.let { it to file }
                }
                require(entries.map { it.first.lowercase() }.distinct().size == entries.size)
                for ((relative, source) in entries) {
                    val out = File(dest, relative)
                    require(out.canonicalFile == File(dest.canonicalFile, relative))
                    out.parentFile?.mkdirs()
                    val failure = copyVerified(out, source.length()) { output -> source.inputStream().use { it.copyTo(output) } }
                    if (failure == null) {
                        files += 1
                        written += relative
                    } else {
                        errors += UiText.Res(R.string.library_error_file_entry, listOf(UiText.Raw(relative), failure))
                    }
                }
            } finally {
                stage.deleteRecursively()
            }
        } ?: return SkinImport(0, listOf(UiText.Res(R.string.library_error_open_zip)))
    }.exceptionOrNull()
    if (copyError != null) {
        errors += UiText.Res(
            R.string.library_error_read_failed,
            listOf(UiText.Raw(copyError.message ?: copyError.javaClass.simpleName)),
        )
    }
    val wrotePng = "atlas.png" in written
    val wroteJson = "atlas.json" in written
    if (wrotePng && !wroteJson) {
        File(dest, "atlas.json").delete()
    } else if (wroteJson && !wrotePng) {
        File(dest, "atlas.png").delete()
    }
    return SkinImport(files, errors)
}

/** Old callers targeting the singleton now install into the pack library, never the backup. */
fun importSkinZip(context: Context, uri: Uri, dest: File): SkinImport =
    if (dest.canonicalFile == skinDir(context).canonicalFile) {
        runCatching { SkinImport(SkinStudio.import(context, uri), emptyList()) }.getOrElse { error ->
            SkinImport(0, listOf(UiText.Res(R.string.library_error_read_failed, listOf(UiText.Raw(error.message.orEmpty())))))
        }
    } else importSkinZipStream(open = { context.contentResolver.openInputStream(uri) }, dest = dest)

/**
 * Sound pack import: extracts the `hit/` and `ui/` trees into `files/sfx/` (docs/assets.md).
 * Archive layout tolerance mirrors the skin importer: entries may sit at the zip root or
 * under one wrapping directory, so both `hit/<family>/just.ogg` and `<pack>/hit/...` work.
 */
fun importSfxZip(context: Context, uri: Uri, dest: File): SkinImport {
    var files = 0
    val errors = mutableListOf<UiText>()
    val copyError = runCatching {
        context.contentResolver.openInputStream(uri)?.use { input ->
            ZipInputStream(input).use { zip ->
                while (true) {
                    val entry = zip.nextEntry ?: break
                    if (entry.isDirectory) {
                        zip.closeEntry()
                        continue
                    }
                    val normalized = entry.name.replace('\\', '/').trimStart('/')
                    val tail = when {
                        normalized.startsWith("hit/") || normalized.startsWith("ui/") -> normalized
                        normalized.contains("/hit/") -> normalized.substringAfter("/hit/").let { "hit/$it" }
                        normalized.contains("/ui/") -> normalized.substringAfter("/ui/").let { "ui/$it" }
                        else -> null
                    }
                    if (tail == null || tail.endsWith('/')) {
                        zip.closeEntry()
                        continue
                    }
                    // Guard against path escape; the sfx tree has no business outside dest.
                    if (tail.contains("..")) {
                        zip.closeEntry()
                        continue
                    }
                    val out = File(dest, tail)
                    out.parentFile?.mkdirs()
                    val failure = copyVerified(out, entry.size) { output -> zip.copyTo(output) }
                    if (failure == null) {
                        files += 1
                    } else {
                        errors += UiText.Res(
                            R.string.library_error_file_entry,
                            listOf(UiText.Raw(entry.name), failure),
                        )
                    }
                    zip.closeEntry()
                }
            }
        } ?: return SkinImport(0, listOf(UiText.Res(R.string.library_error_open_zip)))
    }.exceptionOrNull()
    if (copyError != null) {
        errors += UiText.Res(
            R.string.library_error_read_failed,
            listOf(UiText.Raw(copyError.message ?: copyError.javaClass.simpleName)),
        )
    }
    return SkinImport(files, errors)
}

/**
 * Leaf directory name for one imported package: the song title from `song.json` when present,
 * otherwise the source/archive directory name. Illegal characters are replaced and overlong
 * titles are trimmed with a short hash suffix.
 */
internal fun importedPackageBaseName(title: String, sourceName: String?): String =
    sanitizeFolderName(title) ?: sourceName?.let(::sanitizeFolderName) ?: "song"

/** True when [name] is already taken under [folder] (or [baseDir] when [folder] is null). */
private fun packageNameTaken(baseDir: File, folder: String?, name: String): Boolean {
    val parent = if (folder != null) File(baseDir, folder) else baseDir
    if (File(parent, name).exists()) return true
    // Android's shared storage is case-insensitive; avoid creating sibling folders that
    // collide once copied there.
    return parent.list()?.any { it.equals(name, ignoreCase = true) } == true
}

/**
 * Picks the first free package directory name (`base`, `base_2`, `base_3`, …) that is neither
 * already in [used] for this import batch nor present under [folder] in [baseDir].
 */
internal fun uniquePackageName(
    baseDir: File,
    folder: String?,
    base: String,
    used: MutableSet<String>,
): String {
    var name = base
    var n = 2
    while (true) {
        val key = folder?.let { "$it/$name" } ?: name
        if (key !in used && !packageNameTaken(baseDir, folder, name)) {
            used += key
            return name
        }
        name = "${base}_$n"
        n += 1
    }
}
