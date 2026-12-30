package io.recollectbeat.player

import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.net.Uri
import android.util.Log
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshots.Snapshot
import org.json.JSONObject
import java.io.File
import java.io.OutputStream
import java.util.UUID

internal data class StudioLibrary(
    val presets: List<Pair<String, JSONObject>> = emptyList(),
    val disabled: List<String> = emptyList(),
    val canUndo: Boolean = false,
)

/** All writes run on IO and serialize here. Readers never wait for the compiler or observe staging. */
object SkinStudio {
    private data class Installed(
        val profile: JSONObject,
        val resolved: JSONObject,
        val dir: File,
        val archives: Set<Pair<String, String>>,
    )

    @Volatile private var installed: Installed? = null
    var revision by mutableIntStateOf(0)
        private set

    @Suppress("UNUSED_PARAMETER")
    fun active(context: Context): JSONObject = installed?.resolved ?: JSONObject()
    fun asset(context: Context, ref: String): File? {
        if (ref.matches(Regex("builtin#snapshot-[a-f0-9]{64}"))) {
            return File(context.filesDir, "skin-layouts/${ref.substringAfter('#')}.json").takeIf { it.isFile }
        }
        return skinAsset(listOf(files(context).packs, bundledPacksRoot(context)), ref)
    }
    fun atlasDir(context: Context): File = installed?.dir ?: skinDir(context)
    private fun files(context: Context) = SkinFiles(UserDataStorage.directory(context))

    private fun bundledPacksRoot(context: Context): File {
        val root = File(context.filesDir, "bundled-skins")
        runCatching {
            val index = JSONObject(context.assets.open("skin/packs/index.json").bufferedReader().use { it.readText() })
            val list = index.optJSONArray("packs") ?: return@runCatching
            for (i in 0 until list.length()) {
                val id = list.optString(i, "")
                if (!validPackId(id) || !isBundledSkinPack(id)) continue
                for (name in listOf("skin.json", "atlas.png")) {
                    val bytes = context.assets.open("skin/packs/$id/$name").use { it.readBytes() }
                    val target = File(root, "$id/$name")
                    if (target.isFile && target.length() == bytes.size.toLong() && target.readBytes().contentEquals(bytes)) continue
                    target.parentFile!!.mkdirs()
                    val tmp = File.createTempFile(".bundled-", ".tmp", target.parentFile)
                    try {
                        tmp.writeBytes(bytes)
                        check(tmp.renameTo(target) || (target.delete() && tmp.renameTo(target)))
                    } finally {
                        tmp.delete()
                    }
                }
            }
        }
        return root
    }

    internal fun textures(context: Context, archive: String, slot: String? = null): File {
        val state = installed
        val dir = state?.dir ?: skinDir(context)
        val selected = slot?.let { state?.resolved?.skinMap("components")?.skinMap(it)?.optString("pack") }
        val match = state?.archives?.firstOrNull { (pack, name) ->
            name == archive && (selected.isNullOrEmpty() || selected == pack)
        }
        return if (match == null) File(dir, "anim/textures/$archive") else File(dir, "anim/${match.first}/textures/$archive")
    }

    internal fun stageArchive(slot: String, fallback: String): String {
        val state = installed ?: return fallback
        return resolvedStageArchive(state.resolved.skinMap("components").skinMap(slot))
    }

    /** An installed Studio profile is authoritative; missing archives resolve to empty, not legacy settings. */
    internal fun resolvedStageArchive(part: JSONObject): String {
        if (part.has("legacy_archive")) return part.getString("legacy_archive")
        val clips = part.skinMap("animations")
        val key = clips.skinKeys().firstOrNull()
        return if (key == null) part.skinMap("effect").optString("archive")
        else clips.skinMap(key).optString("archive")
    }

    /** Resolve a v2 layered_image backdrop's `normal` layer to its pack file reference. */
    internal fun backdropImageRef(part: JSONObject?): String? {
        val backdrop = part?.skinMap("backdrop") ?: return null
        if (backdrop.optString("engine") != "layered_image") return null
        val src = when (val normal = backdrop.opt("normal")) {
            is JSONObject -> normal.optString("src")
            is String -> normal
            else -> ""
        }
        if (src.isBlank()) return null
        val pack = part.optString("pack")
        return if (pack.isBlank()) null else "$pack#$src"
    }

    internal fun stageBackdropImage(context: Context): File? {
        val part = installed?.resolved?.skinMap("components")?.skinMap("stage.backdrop")
        return backdropImageRef(part)?.let { asset(context, it) }
    }

    private fun resolve(sources: List<JSONObject>, profile: JSONObject): JSONObject {
        val reply = JSONObject(checkNotNull(RbPlayer.nativeResolveSkin(skinRequest(sources, profile))))
        require(!reply.has("error")) { reply.optString("error") }
        return reply
    }

    private fun compile(plan: JSONObject, packs: File, bundled: File, dest: File) {
        // JNI accepts PNG from a single root. Stage when transcoding WebP or pulling bundled packs.
        val sprites = plan.skinMap("sprites")
        val inputs = sprites.skinKeys().map { sprites.getJSONObject(it) }
            .distinctBy { it.getString("pack") to it.getString("src") }
        val roots = listOf(packs, bundled)
        val converts = inputs.any { it.getString("src").endsWith(".webp", true) }
        val stages = converts || inputs.any { skinAsset(packs, "${it.getString("pack")}#${it.getString("src")}") == null }
        val root = if (stages) File(dest, ".sources") else packs
        if (stages) root.mkdirs()
        for (sprite in inputs) {
            val id = sprite.getString("pack")
            val path = sprite.getString("src")
            val file = requireNotNull(skinAsset(roots, "$id#$path"))
            val bounds = imageBounds(file)
            if (!stages) continue
            val out = File(root, "$id/$path")
            if (out.exists()) continue
            if (bounds.outMimeType == "image/webp") {
                out.parentFile!!.mkdirs()
                val bitmap = requireNotNull(BitmapFactory.decodeFile(file.path))
                try {
                    out.outputStream().use { check(bitmap.compress(Bitmap.CompressFormat.PNG, 100, it)) }
                } finally {
                    bitmap.recycle()
                }
            } else {
                out.parentFile!!.mkdirs()
                file.copyTo(out)
            }
        }
        val reply = JSONObject(checkNotNull(RbPlayer.nativeCompileSkin(plan.toString(), root.path, dest.path)))
        check(reply.optBoolean("ok")) { reply.optString("error", "Atlas compilation failed") }
        if (stages) root.deleteRecursively()
    }

    private fun imageBounds(file: File): BitmapFactory.Options {
        val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        BitmapFactory.decodeFile(file.path, bounds)
        require(bounds.outWidth in 1..8192 && bounds.outHeight in 1..8192 &&
            bounds.outWidth.toLong() * bounds.outHeight <= 16_777_216L) { "Invalid image: ${file.name}" }
        return bounds
    }

    private fun loadTheme(context: Context, plan: JSONObject): SkinTokens {
        val ref = plan.opt("theme") as? String ?: ""
        val data = asset(context, ref)?.skinJson() ?: JSONObject()
        val overrides = plan.skinMap("components").skinMap("ui.chrome").skinMap("params")
        for (field in listOf("panel_alpha", "backdrop_scrim_alpha")) {
            if (overrides.has(field)) data.put(field, overrides.get(field))
        }
        return SkinTokens(data) { path -> asset(context, "${ref.substringBefore('#')}#$path") }
    }

    internal fun profile(): JSONObject = installed?.let { expandedProfile(it.profile, it.resolved) } ?: JSONObject()

    private fun switch(context: Context, profile: JSONObject, strict: Boolean = true): String {
        val store = files(context)
        val bundled = bundledPacksRoot(context)
        val problems = mutableListOf<String>()
        val bundledSources = bundled.listFiles().orEmpty()
            .filter { it.isDirectory && validPackId(it.name) && isBundledSkinPack(it.name) }
            .sortedBy { it.name }.mapNotNull { dir ->
                runCatching { store.descriptor(dir) }.onFailure { problems += "${dir.name}: ${it.message}" }.getOrNull()
            }
        val userSources = store.packs.listFiles().orEmpty()
            .filter { it.isDirectory && validPackId(it.name) && !isBundledSkinPack(it.name) }
            .sortedBy { it.name }.mapNotNull { dir ->
                runCatching { store.descriptor(dir) }.onFailure { problems += "${dir.name}: ${it.message}" }.getOrNull()
            }
        val sources = bundledSources + userSources
        val resolved = resolve(sources, profile)
        problems.forEach { resolved.getJSONArray("warnings").put(it) }
        if (strict) {
            val missing = referencedPacks(profile) - resolved.skinItems("catalog").map { it.getString("id") }.toSet()
            require(missing.isEmpty()) { "Missing packs: $missing" }
            for (key in listOf("slots", "layouts")) {
                val requested = profile.skinMap(key)
                for (slot in requested.skinKeys()) {
                    require(requested.getString(slot) == resolved.skinMap(key).optString(slot)) { "Invalid reference: $slot" }
                }
            }
            if (profile.has("theme")) require(resolved.optString("theme") == profile.getString("theme"))
        }
        val snapshots = profile.skinMap("layout_snapshots")
        for (screen in skinScreens) {
            val snapshot = snapshots.optJSONObject(screen) ?: continue
            val key = "snapshot-" + skinFingerprint(snapshot.toString(), emptyMap())
            if (resolved.skinMap("layouts").optString(screen) == "builtin#$key") {
                File(context.filesDir, "skin-layouts/$key.json").atomicJson(snapshot)
            }
        }
        val tokens = loadTheme(context, resolved)
        val compiler = SkinCompiler(store.packs, File(context.cacheDir, "compiled_skin"), bundled) { plan, packs, dest ->
            compile(plan, packs, bundled, dest)
        }
        val old = atlasDir(context)
        val next = compiler.prepare(resolved)
        val state = Installed(profile.skinCopy(), resolved, next, selectedArchives(resolved))
        val log = store.activate(profile, next, old) { dir -> installSkin(context, dir) }
        installed = state
        Snapshot.withMutableSnapshot {
            publishSkinTokens(tokens)
            invalidateSkinBitmaps()
            PlayfieldSkinCache.clear()
            revision++
        }
        runCatching { compiler.prune(next, old.takeIf { it.parentFile == next.parentFile }) }
        return log
    }

    @Synchronized
    internal fun start(context: Context): String {
        val store = files(context)
        try {
            val migration = !store.current.exists()
            val profile = store.migrate(PlayerSettings.load(context).skinSnapshot())
            if (migration && profile.has("base")) {
                val old = profile.skinMap("legacy_settings")
                val slots = JSONObject()
                for ((slot, prefix) in listOf("stage.backdrop" to "gmbg", "stage.frame" to "gmframe")) {
                    val style = old.optInt(if (prefix == "gmbg") "backgroundStyle" else "frameStyle", -1)
                    val id = "${prefix}_${style.toString().padStart(2, '0')}"
                    slots.put(slot, if (style < 0) DEFAULT_SKIN else "legacy-imported#$id")
                }
                profile.put("slots", slots)
            }
            return switch(context, profile)
        } catch (error: Exception) {
            Log.w("RecollectBeat", "Skin unavailable, restoring last good profile", error)
            if (store.previous.isFile) {
                runCatching { switch(context, store.previous.skinJson()) }.getOrNull()?.let { return it }
            }
            // No marker on failure. Retry migration at next launch; do not overwrite the old skin.
            return installSkin(context, skinDir(context))
        }
    }

    @Synchronized
    internal fun reload(context: Context): String {
        val current = files(context).current
        return if (current.isFile) switch(context, current.skinJson()) else start(context)
    }

    @Synchronized
    internal fun apply(context: Context, profile: JSONObject) = switch(context, profile)

    @Synchronized
    internal fun rollback(context: Context) = switch(context, files(context).previous.skinJson())

    /** Stickers use the same bounded decoder for selection and playback, never a URI in the layout. */
    private fun decodeSticker(file: File, bounds: BitmapFactory.Options? = null): Bitmap {
        require(file.length() in 1L..SKIN_IMAGE_LIMIT.toLong())
        val options = bounds ?: imageBounds(file)
        require(options.outMimeType == "image/png" || options.outMimeType == "image/webp")
        options.inJustDecodeBounds = false
        options.inSampleSize = 1
        while (maxOf(options.outWidth, options.outHeight) > 384 * options.inSampleSize) options.inSampleSize *= 2
        return requireNotNull(BitmapFactory.decodeFile(file.path, options))
    }

    internal fun sticker(context: Context, ref: String): Bitmap =
        decodeSticker(requireNotNull(skinAsset(files(context).packs, ref)))

    @Synchronized
    internal fun importSticker(context: Context, uri: Uri): String {
        require(uri.scheme == "content")
        val store = files(context)
        return requireNotNull(context.contentResolver.openInputStream(uri)).use { input ->
            // Install a normal micro-pack without selecting its UI slot or resetting the live editor.
            store.importImage(input, "ui.chrome", { file ->
                val bounds = imageBounds(file)
                decodeSticker(file, bounds).recycle()
                bounds.outMimeType.substringAfter('/')
            }) { component ->
                val id = component.substringBefore('#')
                val state = installed ?: return@importImage
                if (state.resolved.skinItems("catalog").none { it.getString("id") == id }) {
                    val source = store.descriptor(File(store.packs, id))
                    val pack = resolve(listOf(source), JSONObject()).skinItems("catalog").single()
                    val resolved = state.resolved.skinCopy()
                    resolved.getJSONArray("catalog").put(pack)
                    installed = state.copy(resolved = resolved)
                }
            }
        }
    }

    @Synchronized
    internal fun importImage(context: Context, uri: Uri, slot: String) {
        requireNotNull(context.contentResolver.openInputStream(uri)).use { input ->
            files(context).importImage(input, slot, { imageBounds(it).outMimeType.substringAfter('/') }) { ref ->
                val next = profile()
                next.put("slots", next.skinMap("slots").put(slot, ref))
                next.skinMap("params").remove(slot)
                switch(context, next)
            }
        }
    }

    @Synchronized
    internal fun import(context: Context, uri: Uri): Int {
        val store = files(context)
        return requireNotNull(context.contentResolver.openInputStream(uri)).use { input ->
            store.importZip(input, validate = { source ->
                val reply = resolve(listOf(source), JSONObject())
                require(reply.skinItems("catalog").size == 1) { reply.getJSONArray("warnings").toString() }
            }) { plan ->
                val preset = plan.preset
                if (preset != null) {
                    val profile = preset.getJSONObject("profile")
                    val saved = save(context, preset.optString("name", "Preset"), profile)
                    try {
                        if (referencedPacks(profile).all { File(store.packs, it).isDirectory }) switch(context, profile)
                        else switch(context, this.profile()) // Keep config-only imports for later.
                    } catch (e: Exception) {
                        saved.delete()
                        throw e
                    }
                } else switch(context, JSONObject().put("base", plan.ids.single()))
            }.files
        }
    }

    @Synchronized
    internal fun library(context: Context): StudioLibrary {
        val store = files(context)
        val presets = store.presets.listFiles().orEmpty().filter { it.extension == "json" }
            .sortedByDescending { it.lastModified() }.mapNotNull { file ->
                runCatching { file.name to file.skinJson().also { it.getJSONObject("profile") } }.getOrNull()
            }
        val disabled = File(store.root, "disabled-skins").listFiles().orEmpty()
            .filter { it.isDirectory && validPackId(it.name) }.map { it.name }.sorted()
        return StudioLibrary(presets, disabled, store.previous.isFile)
    }

    /** Capture all edited orientations, without overwriting the editor's live working files. */
    @Synchronized
    internal fun snapshot(context: Context): JSONObject {
        val profile = profile()
        val layouts = profile.skinMap("layouts")
        val snapshots = JSONObject()
        for (screen in skinScreens) {
            val ref = layouts.optString(screen, "")
            val orientations = studioProfiles(screen)
            val edits = orientations.associateWith { studioLayoutFile(files(context).root, it, ref) }
            if (edits.values.none { it.isFile } && !ref.startsWith("builtin#snapshot-")) continue
            val base = asset(context, ref)?.readText()
            val variants = JSONObject()
            for ((orientation, file) in edits) {
                val source = if (file.isFile) file.readText() else base ?: continue
                variants.put(orientation, StudioPlan.read(source, orientation).json())
            }
            val bundle = JSONObject().put("profiles", variants)
            snapshots.put(screen, bundle)
            layouts.put(screen, "builtin#snapshot-" + skinFingerprint(bundle.toString(), emptyMap()))
        }
        return profile.put("layouts", layouts).put("layout_snapshots", snapshots)
    }

    @Synchronized
    internal fun save(context: Context, name: String, profile: JSONObject): File =
        File(files(context).presets, "${UUID.randomUUID()}.json").also { it.atomicJson(skinPreset(name, profile)) }

    @Synchronized
    internal fun removePreset(context: Context, name: String) {
        require(safeSkinPath(name) && '/' !in name && name.endsWith(".json"))
        check(File(files(context).presets, name).delete())
    }

    @Synchronized
    internal fun enablePack(context: Context, id: String, enable: Boolean) {
        val store = files(context)
        require(validPackId(id) && !isBundledSkinPack(id) && id !in referencedPacks(profile()))
        if (!enable) require(id !in referencedPacks(snapshot(context)))
        val live = File(store.packs, id)
        val parked = File(store.root, "disabled-skins/$id")
        val (src, dest) = if (enable) parked to live else live to parked
        dest.parentFile!!.mkdirs()
        check(!dest.exists() && src.renameTo(dest))
        try {
            switch(context, profile())
        } catch (error: Throwable) {
            check(dest.renameTo(src))
            throw error
        }
    }

    @Synchronized
    internal fun export(context: Context, out: OutputStream, preset: JSONObject, includeAssets: Boolean) =
        files(context).export(out, preset, includeAssets)
}
