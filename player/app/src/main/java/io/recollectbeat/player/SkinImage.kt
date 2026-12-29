package io.recollectbeat.player

import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.io.InputStream
import java.util.UUID

internal val looseSkinRoles = linkedMapOf(
    "note.tap" to listOf("tap_local", "tap_opponent"),
    "note.top" to listOf("top_local", "top_opponent"),
    "note.vo" to listOf("vo_local", "vo_opponent"),
    "note.hold" to listOf("long_body_local", "long_body_opponent"),
    "note.slider" to listOf("slider_body"),
    "note.modifiers" to listOf("douji_ring"),
    "stage.judge_line" to listOf("judge_line_local", "judge_line_opponent"),
    "stage.backdrop" to emptyList(),
    "fx.judgement_caption" to listOf("judge_just_00"),
    "ui.chrome" to listOf("bg_select"),
)

internal const val SKIN_IMAGE_LIMIT = 32 * 1024 * 1024

internal fun JSONObject.stickerRef(): String? = (opt("image") as? String)?.takeIf { ref ->
    val path = ref.substringAfter('#', "")
    validPackId(ref.substringBefore('#')) && safeSkinPath(path) &&
        (path.endsWith(".png", true) || path.endsWith(".webp", true))
}

internal fun SkinFiles.stickerChoices(): List<String> = packs.listFiles().orEmpty()
    .filter { it.isDirectory && validPackId(it.name) }.sortedBy { it.name }.flatMap { pack ->
        runCatching { pack.skinFiles() }.getOrDefault(emptyList()).mapNotNull { file ->
            val path = file.relativeTo(pack).path
            if (file.extension.lowercase() !in setOf("png", "webp") || !safeSkinPath(path) ||
                file.length() !in 1L..SKIN_IMAGE_LIMIT.toLong()) null else "${pack.name}#$path"
        }
    }

/** An individual image is a regular, exportable one-component v2 pack. */
internal fun SkinFiles.importImage(
    input: InputStream,
    slot: String,
    extension: (File) -> String,
    activate: (String) -> Unit,
): String {
    val roles = looseSkinRoles.getValue(slot)
    val stage = File(root, ".image-${UUID.randomUUID()}")
    try {
        check(stage.mkdirs())
        val raw = File(stage, "source")
        raw.outputStream().use { out ->
            val buffer = ByteArray(65536)
            var size = 0
            while (true) {
                val n = input.read(buffer)
                if (n < 0) break
                size += n
                require(size <= SKIN_IMAGE_LIMIT)
                out.write(buffer, 0, n)
            }
        }
        val ext = extension(raw)
        require(ext == "png" || ext == "webp")
        val id = "image-${skinFingerprint(slot, mapOf("image" to raw)).take(16)}"
        val path = "image.$ext"
        check(raw.renameTo(File(stage, path)))
        val part = JSONObject().put("id", "image").put("slot", slot)
        when (slot) {
            "stage.backdrop" -> part.put("backdrop", JSONObject().put("engine", "layered_image").put("normal", path))
            "ui.chrome" -> part.put("ui", JSONObject().put(roles.single(), path))
            else -> {
                val sprites = JSONObject()
                roles.forEach { sprites.put(it, JSONObject().put("src", path)) }
                part.put("sprites", sprites)
            }
        }
        File(stage, "skin.json").atomicJson(JSONObject().put("schema_version", 2).put("id", id)
            .put("name", "$slot · ${id.takeLast(6)}").put("components", JSONArray().put(part)))
        val target = File(packs, id)
        packs.mkdirs()
        val fresh = !target.exists()
        if (fresh) check(stage.renameTo(target)) else require(target.treeKey() == stage.treeKey())
        try {
            activate("$id#image")
            return "$id#$path"
        } catch (error: Throwable) {
            if (fresh) target.deleteRecursively()
            throw error
        }
    } finally {
        stage.deleteRecursively()
    }
}
