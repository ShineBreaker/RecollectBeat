package io.recollectbeat.player

import org.json.JSONObject
import java.io.File
import java.util.UUID

internal class SkinCompiler(
    private val packs: File,
    private val cache: File,
    private val extraPacks: File? = null,
    private val compile: (JSONObject, File, File) -> Unit,
) {
    /** A cache entry is immutable. A half-written atlas must never be visible to a reader. */
    fun prepare(resolved: JSONObject): File {
        // JNI canonicalizes its read root even for the transparent built-in overlay.
        check(packs.isDirectory || packs.mkdirs())
        val roots = listOfNotNull(packs, extraPacks)
        val plan = resolved.skinCopy().apply {
            remove("catalog")
            remove("warnings")
        }
        val sources = mutableMapOf<String, File>()
        val copies = mutableMapOf<String, File>()
        fun source(ref: String): File = sources.getOrPut(ref) {
            requireNotNull(skinAsset(roots, ref)) { "Missing skin asset: $ref" }
        }
        val sprites = plan.skinMap("sprites")
        for (role in sprites.skinKeys()) {
            val sprite = sprites.getJSONObject(role)
            source("${sprite.getString("pack")}#${sprite.getString("src")}")
        }
        val ui = plan.skinMap("ui")
        for (key in ui.skinKeys()) {
            require(safeSkinPath(key) && '/' !in key)
            val file = source(ui.getString(key))
            val ext = file.extension.lowercase()
            require(ext in setOf("png", "webp", "jpg", "jpeg"))
            copies["ui/${key.removeSuffix(".$ext")}.$ext"] = file
        }
        for ((pack, archive) in selectedArchives(plan)) {
            require(validPackId(pack) && safeSkinPath(archive) && '/' !in archive)
            val prefix = "anim/$pack"
            copies["$prefix/$archive.anim.json"] = source("$pack#anim/$archive.anim.json")
            val textures = "textures/$archive"
            val dir = roots.map { File(it, "$pack/anim/$textures") }.firstOrNull { it.isDirectory }
                ?: File(packs, "$pack/anim/$textures")
            for (file in dir.listFiles().orEmpty()) {
                if (file.isFile && file.extension.equals("png", true)) {
                    copies["$prefix/$textures/${file.name}"] = source("$pack#anim/$textures/${file.name}")
                }
            }
        }
        val text = plan.toString()
        val key = skinFingerprint("studio-1:$text", sources)
        val target = File(cache, key)
        val required = copies.keys + listOf("atlas.json", "atlas.png", "resolved.json")
        if (target.isDirectory && required.all { File(target, it).isFile } && File(target, "resolved.json").readText() == text) {
            target.setLastModified(System.currentTimeMillis())
            return target
        }
        val pending = File(cache, ".compile-${UUID.randomUUID()}")
        try {
            check(pending.mkdirs())
            File(pending, "anim").mkdir()
            File(pending, "ui").mkdir()
            compile(plan, packs, pending)
            for ((path, file) in copies) file.copyTo(File(pending, path))
            File(pending, "resolved.json").writeText(text)
            check(required.all { File(pending, it).isFile }) { "Incomplete compiled skin" }
            if (target.exists()) check(target.deleteRecursively())
            check(pending.renameTo(target))
            return target
        } finally {
            pending.deleteRecursively()
        }
    }

    fun prune(active: File, previous: File?) {
        val entries = cache.listFiles().orEmpty().filter { it.isDirectory && it.name.matches(Regex("[0-9a-f]{64}")) }
        (listOfNotNull(active, previous) + entries.sortedByDescending { it.lastModified() })
            .distinct().drop(4).forEach { it.deleteRecursively() }
    }
}

/** Never publish a profile or revision until both native consumers accepted the same directory. */
internal fun SkinFiles.activate(
    profile: JSONObject,
    next: File,
    old: File,
    install: (File) -> String,
): String {
    val last = if (current.isFile) runCatching { current.skinJson() }.getOrNull() else null
    try {
        val result = install(next)
        if (profile.toString() != last?.toString()) {
            if (last != null) previous.atomicJson(last)
            current.atomicJson(profile)
        }
        return result
    } catch (error: Throwable) {
        runCatching { install(old) }.exceptionOrNull()?.let { error.addSuppressed(it) }
        throw error
    }
}

internal fun selectedArchives(resolved: JSONObject): Set<Pair<String, String>> = buildSet {
    val clips = resolved.skinMap("animations")
    for (role in clips.skinKeys()) {
        val clip = clips.getJSONObject(role)
        add(clip.getString("pack") to clip.getString("archive"))
    }
    val components = resolved.skinMap("components")
    for (slot in components.skinKeys()) {
        val part = components.getJSONObject(slot)
        for (field in listOf("legacy_archive", "legacy_music", "legacy_result")) {
            if (part.has(field)) add(part.getString("pack") to part.getString(field))
        }
    }
}
