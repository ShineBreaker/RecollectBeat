package io.recollectbeat.player

import android.content.Context
import android.net.Uri
import androidx.documentfile.provider.DocumentFile
import org.json.JSONObject
import java.io.File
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
    val version: Int,
    val versionName: String,
    /** difficulty key → chart file name inside [dir] */
    val charts: Map<String, String>,
    /** difficulty key → level (null allowed in the format) */
    val levels: Map<String, Int?>,
    val skillCoefficients: Map<String, Int?> = emptyMap(),
    val type4: Map<String, Boolean>,
    val coverFile: File?,
    val hasAudio: Boolean,
    /** Song genre index 0..6, or -1 when the package carries none (docs/chart-format.md §2.6). */
    val genreId: Int = -1,
    /** Resolved genre name (package text, else the taxonomy table), "" when unknown. */
    val genre: String = "",
    /** Song BPM: the package value, else read from a chart head during the scan; null = unknown. */
    val bpm: Double? = null,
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

/**
 * Root of the imported library; songs live in per-song subdirectories.
 *
 * Private storage on purpose: HyperOS 3 (Android 16) rejects an app writing its own
 * app-specific external dir (`Android/data/<pkg>`) with EACCES, so `getExternalFilesDir()`
 * is unusable there. The private dir works on every device; SAF import below is the only
 * sanctioned way in, which also matches how the arcade data is distributed.
 */
fun songsDir(context: Context): File = File(context.filesDir, "songs")

/**
 * Generation and genre names, loaded from the single `assets/taxonomy.json` shared with the
 * exporter (the exporter writes the names into `song.json`; folder names come from here).
 * [generations] is indexed by `version` (index 0 blank = unknown); [genres] by `genre_id`.
 */
data class Taxonomy(val generations: List<String>, val genres: List<String>) {
    fun generationName(version: Int): String? =
        generations.getOrNull(version)?.takeIf { it.isNotBlank() }

    fun genreName(genreId: Int): String? = genres.getOrNull(genreId)

    companion object {
        /** Fallback when the asset cannot be read; keep in sync with `assets/taxonomy.json`. */
        fun builtin(): Taxonomy = Taxonomy(
            generations = listOf("", "REFLEC BEAT", "limelight", "colette", "groovin'!!", "VOLZZA", "悠久のリフレシア"),
            genres = listOf("动画", "联动", "古典", "原创", "东方", "VOCALOID", "ひなビタ"),
        )

        fun load(context: Context): Taxonomy = runCatching {
            val text = context.assets.open("taxonomy.json").bufferedReader().use { it.readText() }
            parseTaxonomy(text)
        }.getOrDefault(builtin())
    }
}

/** Parses `taxonomy.json`; missing or malformed parts fall back to the builtin table. */
fun parseTaxonomy(text: String): Taxonomy {
    val builtin = Taxonomy.builtin()
    val json = runCatching { JSONObject(text) }.getOrNull() ?: return builtin
    fun names(key: String, fallback: List<String>): List<String> {
        val array = json.optJSONArray(key) ?: return fallback
        val values = (0 until array.length()).map { array.optString(it) }
        return if (values.size == fallback.size) values else fallback
    }
    return Taxonomy(names("generations", builtin.generations), names("genres", builtin.genres))
}

/** Folder shown for packages that live directly under the library root (no physical folder). */
const val UNCLASSIFIED_FOLDER = "未分类"

/** One classification folder and its packages. */
data class SongFolder(val name: String, val songs: List<SongEntry>)

/** Scan result: classification folders plus the packages of the root (the unclassified view). */
data class Library(val folders: List<SongFolder>, val rootSongs: List<SongEntry>) {
    val allSongs: List<SongEntry>
        get() = rootSongs + folders.flatMap { it.songs }

    val songCount: Int
        get() = rootSongs.size + folders.sumOf { it.songs.size }
}

/** What a package is filed by when it is imported or the library is organized. */
enum class ClassifyKey { Generation, Genre, Artist, None }

/** Folder a package belongs to under [key], or null for the library root. */
fun classifyFolder(version: Int, genreId: Int, artist: String, key: ClassifyKey, taxonomy: Taxonomy): String? =
    when (key) {
        ClassifyKey.Generation -> taxonomy.generationName(version)
        ClassifyKey.Genre -> taxonomy.genreName(genreId)
        ClassifyKey.Artist -> sanitizeFolderName(artist)
        ClassifyKey.None -> null
    }

fun classifyFolder(entry: SongEntry, key: ClassifyKey, taxonomy: Taxonomy): String? =
    classifyFolder(entry.version, entry.genreId, entry.artist, key, taxonomy)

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
        trimmed != UNCLASSIFIED_FOLDER && trimmed.length <= 80 &&
        trimmed.none { it == '/' || it == '\\' || it < ' ' }
}

/** The few manifest fields classification needs, read leniently from an untrusted `song.json`. */
data class ManifestLite(val version: Int, val genreId: Int, val artist: String)

fun parseManifestLite(text: String): ManifestLite {
    val json = runCatching { JSONObject(text) }.getOrNull()
        ?: return ManifestLite(0, -1, "")
    return ManifestLite(
        version = json.optInt("version", 0),
        genreId = json.optInt("genre_id", -1),
        artist = json.optString("artist", ""),
    )
}

/** Where an import puts its packages: by the chosen key, at the root, or in a named folder. */
sealed interface ImportTarget {
    data class Auto(val key: ClassifyKey) : ImportTarget
    data object Root : ImportTarget
    data class Folder(val name: String) : ImportTarget
}

fun resolveImportFolder(target: ImportTarget, lite: ManifestLite, taxonomy: Taxonomy): String? =
    when (target) {
        is ImportTarget.Auto -> classifyFolder(lite.version, lite.genreId, lite.artist, target.key, taxonomy)
        ImportTarget.Root -> null
        is ImportTarget.Folder -> target.name.takeIf(::isValidFolderName)
    }

/** Skin root: `atlas.json`/`atlas.png` plus `ui/<name>.png`, imported through SAF. */
fun skinDir(context: Context): File = File(context.filesDir, "skin")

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

private fun parseEntry(dir: File, taxonomy: Taxonomy): SongEntry? {
    val manifestFile = File(dir, "song.json")
    if (!manifestFile.isFile) return null
    val json = runCatching { JSONObject(manifestFile.readText()) }.getOrNull() ?: return null
    val charts = json.stringMap("charts")
    if (charts.isEmpty()) return null
    // Format constraint: chart files must live inside the song directory itself.
    if (charts.values.any { it.contains('/') || it.contains("..") || !File(dir, it).isFile }) {
        return null
    }
    val coverName = if (json.isNull("cover")) null else json.optString("cover")
    val coverFile = coverName
        ?.takeIf { it.isNotBlank() && !it.contains('/') && !it.contains("..") }
        ?.let { File(dir, it) }
        ?.takeIf { it.isFile }
    val audioName = if (json.isNull("audio")) null else json.optString("audio")
    val genreId = json.optInt("genre_id", -1)
    val genre = json.optString("genre", "")
        .takeIf { it.isNotBlank() }
        ?: taxonomy.genreName(genreId)
        ?: ""
    val bpm = if (json.isNull("bpm")) {
        // Older packages carry no BPM: read it from a chart head (HARD first, like the exporter).
        val ordered = listOf("h", "w", "m", "b", "s")
        ordered.firstNotNullOfOrNull { diff -> charts[diff]?.let { readStartBpm(File(dir, it)) } }
    } else {
        json.optDouble("bpm", Double.NaN).takeIf { it.isFinite() && it > 0.0 }
    }
    return SongEntry(
        dir = dir,
        id = json.optString("id", ""),
        title = json.optString("title", dir.name),
        artist = json.optString("artist", ""),
        version = json.optInt("version", 0),
        versionName = json.optString("version_name", ""),
        charts = charts,
        levels = json.levelMap("levels"),
        skillCoefficients = json.levelMap("skill_coefficients"),
        type4 = json.boolMap("type4"),
        coverFile = coverFile,
        hasAudio = audioName != null && File(dir, audioName).isFile,
        genreId = genreId,
        genre = genre,
        bpm = bpm,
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
fun scanLibrary(root: File, taxonomy: Taxonomy): Library {
    val byTitle = compareBy(String.CASE_INSENSITIVE_ORDER, SongEntry::title)
    val dirs = root.listFiles { file -> file.isDirectory } ?: return Library(emptyList(), emptyList())
    val rootSongs = ArrayList<SongEntry>()
    val folders = ArrayList<SongFolder>()
    for (child in dirs) {
        parseEntry(child, taxonomy)?.let {
            rootSongs += it
            continue
        }
        val inside = child.listFiles { file -> file.isDirectory }
            ?.mapNotNull { parseEntry(it, taxonomy) }
            ?.sortedWith(byTitle)
            .orEmpty()
        if (inside.isEmpty()) continue
        if (child.name == UNCLASSIFIED_FOLDER) rootSongs += inside
        else folders += SongFolder(child.name, inside)
    }
    return Library(
        folders = folders.sortedWith(compareBy(String.CASE_INSENSITIVE_ORDER, SongFolder::name)),
        rootSongs = rootSongs.sortedWith(byTitle),
    )
}

/** Outcome of [organizeLibrary]: packages moved, left where they were, and problems hit. */
data class OrganizeResult(val moved: Int, val stayed: Int, val errors: List<String>)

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
fun organizeLibrary(root: File, key: ClassifyKey, taxonomy: Taxonomy): OrganizeResult {
    val library = scanLibrary(root, taxonomy)
    var moved = 0
    var stayed = 0
    val errors = ArrayList<String>()
    for (entry in library.rootSongs) {
        val folder = classifyFolder(entry, key, taxonomy)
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
            errors += "${entry.dir.name}: target exists"
            stayed++
            continue
        }
        if (moveDirectory(entry.dir, target)) moved++
        else {
            errors += "${entry.dir.name}: move failed"
            stayed++
        }
    }
    return OrganizeResult(moved, stayed, errors)
}

/**
 * Moves one package into [targetFolder] (null = the library root), keeping its directory
 * name. Returns null on success (including already-there), or why it refused.
 */
fun movePackage(root: File, entry: SongEntry, targetFolder: String?): String? {
    if (targetFolder != null && !isValidFolderName(targetFolder)) {
        return "invalid folder name: $targetFolder"
    }
    val folderDir = targetFolder?.let { File(root, it) } ?: root
    if (entry.dir.parentFile?.canonicalFile == folderDir.canonicalFile) return null
    val target = File(folderDir, entry.dir.name)
    if (target.exists()) return "target exists: ${targetFolder ?: UNCLASSIFIED_FOLDER}/${entry.dir.name}"
    return if (moveDirectory(entry.dir, target)) null else "move failed: ${entry.dir.name}"
}

data class ImportResult(
    val songs: Int,
    val files: Int,
    val skipped: Int,
    val errors: List<String>,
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
): String? {
    val failure = runCatching {
        out.outputStream().use(write)
    }.exceptionOrNull()
    if (failure != null) {
        out.delete()
        return failure.message ?: "write failed"
    }
    if (!out.isFile) return "not written"
    if (sourceSize >= 0 && out.length() != sourceSize) {
        out.delete()
        return "truncated (${out.length()}/$sourceSize bytes)"
    }
    return null
}

/** Reads a manifest through SAF, capped: classification only needs the head of the file. */
private fun readManifestLite(context: Context, dir: DocumentFile): ManifestLite {
    val manifest = dir.findFile("song.json") ?: return ManifestLite(0, -1, "")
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
    }.getOrNull() ?: return ManifestLite(0, -1, "")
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
 * all work), then filed under [target] — by default the classification key. Existing files
 * are overwritten; directory names are sanitized so re-imports update in place, and a name
 * repeated inside one target folder gets a numeric suffix.
 */
fun importTree(
    context: Context,
    tree: Uri,
    dest: File,
    target: ImportTarget = ImportTarget.Auto(ClassifyKey.Generation),
    taxonomy: Taxonomy = Taxonomy.builtin(),
): ImportResult {
    val root = DocumentFile.fromTreeUri(context, tree)
        ?: return ImportResult(0, 0, 0, listOf("cannot open tree"))
    val packages = collectPackages(root)
    if (packages.isEmpty()) {
        return ImportResult(0, 0, 0, listOf("no song.json found in the selected tree"))
    }
    var files = 0
    val errors = mutableListOf<String>()
    val used = HashSet<String>()
    for (pkgDir in packages) {
        val base = sanitizeName(pkgDir.name ?: "imported")
        val folder = resolveImportFolder(target, readManifestLite(context, pkgDir), taxonomy)
        var name = base
        var n = 2
        while (!used.add("$folder/$name")) name = "${base}_$n".also { n += 1 }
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
            if (problem == null) files += 1 else errors += "${name}/$fileName: $problem"
        }
    }
    return ImportResult(packages.size, files, 0, errors)
}

/**
 * Imports a zip archive. Every entry ending in `song.json` marks a package root; the flat files
 * beside it (the format forbids nested files inside a package) are extracted into [dest] under a
 * directory named after the package root, filed by [target]. Works for a single package, a whole
 * library, and an archive that wraps everything in extra directories, which is how release packs
 * are shipped. [open] is called once per pass, so a reopenable source (a Uri, a file) is needed.
 */
fun importZipStream(
    open: () -> java.io.InputStream?,
    dest: File,
    target: ImportTarget = ImportTarget.Auto(ClassifyKey.Generation),
    taxonomy: Taxonomy = Taxonomy.builtin(),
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
        } ?: return ImportResult(0, 0, 0, listOf("cannot open archive"))
    }.exceptionOrNull()
    if (scanError != null) return ImportResult(0, 0, 0, listOf("cannot read archive: ${scanError.message}"))

    fun isUnsafe(name: String): Boolean =
        name.startsWith('/') || name.contains("\\") || name.split('/').any { it == ".." }

    val roots = LinkedHashSet<String>()
    for (name in names) {
        if (isUnsafe(name)) continue
        if (name == "song.json") roots += "" else if (name.endsWith("/song.json")) {
            roots += name.removeSuffix("song.json").trimEnd('/')
        }
    }
    if (roots.isEmpty()) return ImportResult(0, 0, 0, listOf("no song.json in the archive"))

    // Root directory -> destination folder/leaf path; later duplicates get a numeric suffix.
    val targetOf = HashMap<String, String>(roots.size)
    val used = HashSet<String>(roots.size)
    for (root in roots) {
        val base = if (root.isEmpty()) "imported" else sanitizeName(root.substringAfterLast('/'))
        val folder = resolveImportFolder(target, liteOf[root] ?: ManifestLite(0, -1, ""), taxonomy)
        var name = base
        var n = 2
        while (!used.add("$folder/$name")) name = "${base}_$n".also { n += 1 }
        targetOf[root] = folder?.let { "$it/$name" } ?: name
    }

    // Pass 2: extract only the flat files that sit directly inside a package root.
    var files = 0
    val errors = mutableListOf<String>()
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
                    if (failure == null) files += 1 else errors += "$name: $failure"
                    zip.closeEntry()
                }
            }
        }
    }.exceptionOrNull()
    if (copyError != null) errors += "read error: ${copyError.message}"
    return ImportResult(roots.size, files, 0, errors)
}

fun importZip(
    context: Context,
    uri: Uri,
    dest: File,
    target: ImportTarget = ImportTarget.Auto(ClassifyKey.Generation),
    taxonomy: Taxonomy = Taxonomy.builtin(),
): ImportResult = importZipStream(
    open = { context.contentResolver.openInputStream(uri) },
    dest = dest,
    target = target,
    taxonomy = taxonomy,
)

/**
 * Maps an archive/lookup name to a path under the skin root, or null when the entry is not part
 * of a skin (the release pack has an extra wrapper directory, so only the tail decides).
 * Accepted: `atlas.png`, `atlas.json`, `assets-manifest.json`, `ui/<name>.png`.
 */
private fun skinRelativePath(name: String): String? {
    if (name.contains('\\') || name.startsWith('/')) return null
    val parts = name.split('/').filter { it.isNotEmpty() }
    if (parts.isEmpty() || parts.any { it == ".." || it == "." }) return null
    val file = parts.last()
    val parent = parts.getOrNull(parts.size - 2)
    val anim = parts.lastIndexOf("anim")
    if (anim >= 0) {
        val tail = parts.drop(anim)
        val accepted = when (tail.size) {
            2 -> file.endsWith(".anim.json")
            4 -> tail[1] == "textures" && file.endsWith(".png")
            else -> false
        }
        return if (accepted) tail.joinToString("/") else null
    }
    return when {
        file == "atlas.png" || file == "atlas.json" || file == "assets-manifest.json" -> file
        parent == "ui" && file.endsWith(".png") -> "ui/$file"
        else -> null
    }
}

/** Result of a skin import: how many files landed, plus per-entry problems. */
data class SkinImport(val files: Int, val errors: List<String>)

/** Imports a skin zip into [dest]; unknown entries are ignored so a stray file cannot break it. */
fun importSkinZip(context: Context, uri: Uri, dest: File): SkinImport {
    var files = 0
    val errors = mutableListOf<String>()
    val copyError = runCatching {
        context.contentResolver.openInputStream(uri)?.use { input ->
            ZipInputStream(input).use { zip ->
                while (true) {
                    val entry = zip.nextEntry ?: break
                    val relative = if (entry.isDirectory) null else skinRelativePath(entry.name)
                    if (relative == null) {
                        zip.closeEntry()
                        continue
                    }
                    val out = File(dest, relative)
                    out.parentFile?.mkdirs()
                    val failure = copyVerified(out, entry.size) { output -> zip.copyTo(output) }
                    if (failure == null) files += 1 else errors += "${entry.name}: $failure"
                    zip.closeEntry()
                }
            }
        } ?: return SkinImport(0, listOf("cannot open archive"))
    }.exceptionOrNull()
    if (copyError != null) errors += "read error: ${copyError.message}"
    return SkinImport(files, errors)
}

/**
 * Sound pack import: extracts the `hit/` and `ui/` trees into `files/sfx/` (docs/assets.md).
 * Archive layout tolerance mirrors the skin importer: entries may sit at the zip root or
 * under one wrapping directory, so both `hit/<family>/just.ogg` and `<pack>/hit/...` work.
 */
fun importSfxZip(context: Context, uri: Uri, dest: File): SkinImport {
    var files = 0
    val errors = mutableListOf<String>()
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
                    if (failure == null) files += 1 else errors += "${entry.name}: $failure"
                    zip.closeEntry()
                }
            }
        } ?: return SkinImport(0, listOf("cannot open archive"))
    }.exceptionOrNull()
    if (copyError != null) errors += "read error: ${copyError.message}"
    return SkinImport(files, errors)
}

private fun sanitizeName(name: String): String =
    name.replace(Regex("[/\\\\\\x00-\\x1f]"), "_").trim().ifBlank { "imported" }
