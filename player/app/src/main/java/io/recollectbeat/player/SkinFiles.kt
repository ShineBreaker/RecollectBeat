package io.recollectbeat.player

import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.io.InputStream
import java.io.OutputStream
import java.nio.file.Files
import java.nio.file.StandardCopyOption
import java.security.MessageDigest
import java.util.UUID
import java.util.zip.CRC32
import java.util.zip.ZipEntry
import java.util.zip.ZipFile
import java.util.zip.ZipOutputStream

private const val MIB = 1024 * 1024L
private const val ENTRY_LIMIT = 8192
private const val TOTAL_LIMIT = 512 * MIB
private val packId = Regex("[a-zA-Z0-9_-][a-zA-Z0-9_ .-]{0,127}")
private val legacyAudioTypes = setOf("wav", "ogg", "mp3", "flac", "aac", "m4a")
private val assetTypes = setOf("json", "png", "webp", "jpg", "jpeg", "ttf", "otf") + legacyAudioTypes

internal fun validPackId(id: String) = packId.matches(id) && !id.endsWith('.') && id == id.trim() && !id.equals("builtin", true)

internal fun legacyAudioPath(parts: List<String>): String? {
    if (parts.last().substringAfterLast('.').lowercase() !in legacyAudioTypes) return null
    val key = parts.indexOfLast { it == "hit" || it == "ui" }
    if (key < 0 || parts.size - key !in 2..(if (parts[key] == "hit") 3 else 2)) return null
    return parts.drop(if (parts.getOrNull(key - 1) == "sfx") key - 1 else key).joinToString("/")
}

internal fun safeSkinPath(path: String): Boolean {
    if (path.length !in 1..512 || path.any { it.isISOControl() || it in "\\:#" }) return false
    val parts = path.split('/')
    return parts.size <= 16 && parts.all { it.isNotBlank() && it != "." && it != ".." && it.length <= 240 }
}

internal fun skinAsset(packs: File, ref: String): File? {
    val id = ref.substringBefore('#')
    val path = ref.substringAfter('#', "")
    if (!validPackId(id) || !safeSkinPath(path)) return null
    val file = File(packs, "$id/$path")
    return file.takeIf { it.isFile && it.canonicalFile == File(packs.canonicalFile, "$id/$path") }
}

internal fun skinAsset(roots: List<File>, ref: String): File? =
    roots.firstNotNullOfOrNull { skinAsset(it, ref) }

internal fun File.skinJson(): JSONObject {
    require(length() in 1..(4 * MIB)) { "Invalid JSON size: $name" }
    val text = readText()
    // Android's recursive JSON parser has no nesting limit of its own.
    var depth = 0
    var quoted = false
    var escaped = false
    for (c in text) {
        when {
            escaped -> escaped = false
            quoted && c == '\\' -> escaped = true
            c == '"' -> quoted = !quoted
            quoted -> continue
            c == '[' || c == '{' -> require(++depth <= 80) { "JSON nesting limit: $name" }
            c == ']' || c == '}' -> require(--depth >= 0)
        }
    }
    require(!quoted && depth == 0)
    return JSONObject(text)
}

internal fun File.atomicJson(data: JSONObject) {
    parentFile!!.mkdirs()
    val tmp = File.createTempFile(".profile-", ".tmp", parentFile)
    try {
        tmp.outputStream().use { out ->
            out.write(data.toString().toByteArray())
            out.fd.sync()
        }
        Files.move(tmp.toPath(), toPath(), StandardCopyOption.ATOMIC_MOVE, StandardCopyOption.REPLACE_EXISTING)
    } finally {
        tmp.delete()
    }
}

internal fun File.skinFiles(): List<File> {
    val base = canonicalFile.toPath()
    return walkTopDown().onEnter {
        val canonical = it.canonicalFile.toPath()
        require(canonical.startsWith(base) && it.relativeTo(this).path.count { c -> c == '/' } < 16)
        true
    }.onFail { _, error -> throw error }.filter { it.isFile }.take(ENTRY_LIMIT + 1).toList().also { files ->
        require(files.size <= ENTRY_LIMIT && files.all { it.canonicalFile.toPath().startsWith(base) })
    }.sortedBy { it.relativeTo(this).path }
}

/** Include lengths so adjacent names/contents cannot alias, even with embedded delimiters. */
internal fun skinFingerprint(plan: String, files: Map<String, File>): String {
    val sha = MessageDigest.getInstance("SHA-256")
    fun field(value: String) {
        val bytes = value.toByteArray()
        sha.update("${bytes.size}:".toByteArray())
        sha.update(bytes)
    }
    field(plan)
    val buffer = ByteArray(64 * 1024)
    for ((name, file) in files.toSortedMap()) {
        field(name)
        field(file.length().toString())
        file.inputStream().use { input ->
            while (true) {
                val n = input.read(buffer)
                if (n < 0) break
                sha.update(buffer, 0, n)
            }
        }
    }
    return sha.digest().joinToString("") { "%02x".format(it) }
}

internal fun File.treeKey() = skinFingerprint("pack", skinFiles().associateBy { it.relativeTo(this).path })

internal data class SkinImportPlan(val ids: List<String>, val preset: JSONObject?, val files: Int)

internal class SkinFiles(val root: File) {
    val packs = File(root, "skins")
    val current = File(root, "active_profile.json")
    val previous = File(root, "previous_profile.json")
    val presets = File(root, "presets")

    /** Migration is retryable even if the process died between copying and activating. */
    fun migrate(settings: JSONObject): JSONObject {
        check(packs.isDirectory || packs.mkdirs())
        if (current.isFile) return current.skinJson()
        val legacy = File(root, "skin")
        val profile = JSONObject().put("legacy_settings", settings)
        if (!legacy.isDirectory || legacy.listFiles().isNullOrEmpty()) return profile
        val id = "legacy-imported"
        val target = File(packs, id)
        val original = legacy.treeKey()
        if (!target.exists()) {
            packs.mkdirs()
            val pending = File(packs, ".migration-${UUID.randomUUID()}")
            try {
                check(legacy.copyRecursively(pending) && pending.treeKey() == original)
                check(pending.renameTo(target))
            } finally {
                pending.deleteRecursively()
            }
        }
        check(target.treeKey() == original) { "Legacy copy differs from original" }
        return profile.put("base", id)
    }

    fun descriptor(dir: File): JSONObject {
        require(validPackId(dir.name))
        val files = dir.skinFiles().map { it.relativeTo(dir).path }.filter { safeSkinPath(it) }
        val item = JSONObject().put("id", dir.name).put("files", JSONArray(files))
        if ("skin.json" in files) {
            val manifest = File(dir, "skin.json").skinJson()
            if (manifest.optInt("schema_version", 1) != 1 || manifest.has("components")) {
                require(manifest.getString("id") == dir.name)
                item.put("manifest", manifest)
            }
        }
        if ("atlas.json" in files && "atlas.png" in files) item.put("atlas", File(dir, "atlas.json").skinJson())
        return item
    }

    /** Stage all entries first. No existing package is ever merged or overwritten. */
    fun importZip(input: InputStream, validate: (JSONObject) -> Unit, activate: (SkinImportPlan) -> Unit): SkinImportPlan {
        val temp = File(root, ".skin-import-${UUID.randomUUID()}")
        val newPacks = mutableListOf<File>()
        try {
            check(temp.mkdirs())
            val raw = File(temp, "raw")
            unpackSkin(input, raw)
            val files = raw.skinFiles()
            val preset = files.singleOrNull { it.name == "preset.json" && it.parentFile == raw }?.skinJson()
            val staged = File(temp, "packs")
            val candidates = if (preset != null) {
                require(preset.optInt("schema_version") == 1 && preset.has("profile"))
                File(raw, "skins").listFiles().orEmpty().toList()
            } else {
                val manifests = files.filter { it.name == "skin.json" }
                require(manifests.size <= 1)
                val manifest = manifests.singleOrNull()
                val meta = manifest?.skinJson()
                val modern = meta != null && (meta.optInt("schema_version", 1) != 1 || meta.has("components"))
                val id = if (modern) meta.getString("id") else "legacy-${raw.treeKey().take(16)}"
                require(validPackId(id))
                val dir = File(staged, id)
                for (file in files) {
                    val path = if (modern) {
                        val base = requireNotNull(manifest.parentFile)
                        if (!file.toPath().startsWith(base.toPath())) continue
                        file.relativeTo(base).path
                    } else skinRelativePath(file.relativeTo(raw).path) ?: continue
                    val out = File(dir, path)
                    out.parentFile!!.mkdirs()
                    check(!out.exists() && file.renameTo(out)) { "Duplicate skin file: $path" }
                }
                listOf(dir)
            }
            require(candidates.size <= 64)
            val pending = candidates.map { dir ->
                require(dir.isDirectory && validPackId(dir.name) && !isBundledSkinPack(dir.name))
                val item = descriptor(dir)
                require(item.getJSONArray("files").length() > 0)
                validate(item)
                val target = File(packs, dir.name)
                require(!target.exists() || target.treeKey() == dir.treeKey()) { "Pack ID conflict: ${dir.name}" }
                dir to target
            }
            val plan = SkinImportPlan(candidates.map { it.name }, preset, candidates.sumOf { it.skinFiles().size } + if (preset == null) 0 else 1)
            packs.mkdirs()
            for ((dir, target) in pending) {
                if (!target.exists()) {
                    check(dir.renameTo(target))
                    newPacks += target
                }
            }
            activate(plan)
            return plan
        } catch (error: Throwable) {
            newPacks.forEach { it.deleteRecursively() }
            throw error
        } finally {
            temp.deleteRecursively()
        }
    }

    fun export(output: OutputStream, preset: JSONObject, includeAssets: Boolean) {
        val ids = if (includeAssets) referencedPacks(preset.getJSONObject("profile")) else emptySet()
        ZipOutputStream(output.buffered()).use { zip ->
            zip.putNextEntry(ZipEntry("preset.json"))
            zip.write(preset.toString().toByteArray())
            zip.closeEntry()
            var total = 0L
            var count = 1
            for (id in ids.sorted()) {
                require(validPackId(id))
                val dir = File(packs, id)
                require(dir.isDirectory) { "Missing pack: $id" }
                for (asset in dir.skinFiles()) {
                    if (asset.extension.lowercase() !in assetTypes) continue
                    val path = "skins/$id/${asset.relativeTo(dir).path}"
                    total += asset.length()
                    require(safeSkinPath(path) && ++count <= ENTRY_LIMIT && total <= TOTAL_LIMIT && asset.length() <= 96 * MIB)
                    zip.putNextEntry(ZipEntry(path))
                    asset.inputStream().use { it.copyTo(zip) }
                    zip.closeEntry()
                }
            }
        }
    }
}

/** ZipFile requires an intact central directory. Bound compressed input and actual inflation separately. */
internal fun unpackSkin(input: InputStream, raw: File) {
    val archive = File(raw.parentFile, "input.zip")
    val buffer = ByteArray(64 * 1024)
    archive.outputStream().use { out ->
        var size = 0L
        while (true) {
            val n = input.read(buffer)
            if (n < 0) break
            size += n
            require(size <= TOTAL_LIMIT + 8 * MIB)
            out.write(buffer, 0, n)
        }
    }
    ZipFile(archive).use { zip ->
        require(zip.size() in 1..ENTRY_LIMIT)
        var total = 0L
        val seen = hashSetOf<String>()
        for (entry in zip.entries()) {
            val path = entry.name.removeSuffix("/")
            require(safeSkinPath(path) && seen.add(path.lowercase())) { "Unsafe or duplicate path: $path" }
            val file = File(raw, path)
            if (entry.isDirectory || file.extension.lowercase() !in assetTypes) continue
            require(entry.size in 0..96 * MIB && total + entry.size <= TOTAL_LIMIT)
            require(file.canonicalFile == File(raw.canonicalFile, path))
            file.parentFile!!.mkdirs()
            val crc = CRC32()
            var size = 0L
            zip.getInputStream(entry).use { src ->
                file.outputStream().use { out ->
                    while (true) {
                        val n = src.read(buffer)
                        if (n < 0) break
                        size += n
                        require(size <= entry.size)
                        crc.update(buffer, 0, n)
                        out.write(buffer, 0, n)
                    }
                }
            }
            require(size == entry.size && crc.value == entry.crc) { "Damaged entry: $path" }
            total += size
        }
    }
}
