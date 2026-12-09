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
private val DIFFS = listOf("b", "m", "h", "s", "w")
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

private fun parseEntry(dir: File): SongEntry? {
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
    )
}

/** Scans `root`'s immediate subdirectories for song packages. Broken packages are skipped. */
fun scanLibrary(root: File): List<SongEntry> {
    val dirs = root.listFiles { file -> file.isDirectory } ?: return emptyList()
    return dirs.mapNotNull(::parseEntry)
        .sortedWith(compareBy(String.CASE_INSENSITIVE_ORDER) { it.title })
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

/**
 * Copies a SAF-picked tree into [dest]: either one song package (a directory that directly
 * contains `song.json`) or a container of song packages (each immediate child with `song.json`
 * becomes its own directory under `dest`). Existing files are overwritten. Directory names are
 * sanitized but otherwise preserved so re-imports update in place.
 */
fun importTree(context: Context, tree: Uri, dest: File): ImportResult {
    val root = DocumentFile.fromTreeUri(context, tree)
        ?: return ImportResult(0, 0, 0, listOf("cannot open tree"))
    val packages: List<Pair<DocumentFile, String>> = when {
        root.findFile("song.json") != null ->
            listOf(root to sanitizeName(root.name ?: "imported"))
        else -> {
            val children = root.listFiles().filter { it.isDirectory }
            children.mapNotNull { child ->
                if (child.findFile("song.json") != null) {
                    child to sanitizeName(child.name ?: child.hashCode().toString(16))
                } else {
                    null
                }
            }
        }
    }
    if (packages.isEmpty()) {
        return ImportResult(0, 0, 0, listOf("no song.json found in the selected tree"))
    }
    var files = 0
    val errors = mutableListOf<String>()
    for ((pkgDir, name) in packages) {
        val target = File(dest, name)
        target.mkdirs()
        for (file in pkgDir.listFiles()) {
            if (!file.isFile) continue // packages are flat; nested dirs are not part of the format
            val fileName = file.name ?: continue
            if (fileName.contains('/') || fileName.contains("..")) continue
            val out = File(target, fileName)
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
 * directory named after the package root. Works for a single package, a whole library, and an
 * archive that wraps everything in extra directories, which is how release packs are shipped.
 */
fun importZip(context: Context, uri: Uri, dest: File): ImportResult {
    // Pass 1: collect entry names so we can locate the package roots before writing anything.
    val names = ArrayList<String>(512)
    val scanError = runCatching {
        context.contentResolver.openInputStream(uri)?.use { input ->
            ZipInputStream(input).use { zip ->
                while (true) {
                    val entry = zip.nextEntry ?: break
                    names += entry.name
                    zip.closeEntry()
                }
            }
        } ?: return ImportResult(0, 0, 0, listOf("cannot open archive"))
    }.exceptionOrNull()
    if (scanError != null) return ImportResult(0, 0, 0, listOf("cannot read archive: ${scanError.message}"))

    val roots = LinkedHashSet<String>()
    for (name in names) {
        if (name == "song.json") roots += "" else if (name.endsWith("/song.json")) {
            roots += name.removeSuffix("song.json").trimEnd('/')
        }
    }
    if (roots.isEmpty()) return ImportResult(0, 0, 0, listOf("no song.json in the archive"))

    // Root directory -> destination name; later duplicates get a numeric suffix.
    val targetOf = HashMap<String, String>(roots.size)
    val used = HashSet<String>(roots.size)
    for (root in roots) {
        val base = if (root.isEmpty()) "imported" else sanitizeName(root.substringAfterLast('/'))
        var name = base
        var n = 2
        while (!used.add(name)) name = "${base}_$n".also { n += 1 }
        targetOf[root] = name
    }

    fun isUnsafe(name: String): Boolean =
        name.startsWith('/') || name.contains("\\") || name.split('/').any { it == ".." }

    // Pass 2: extract only the flat files that sit directly inside a package root.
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
                    val out = File(File(dest, target), fileName)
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
