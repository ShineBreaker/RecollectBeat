package io.recollectbeat.player

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.dp
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import java.io.ByteArrayInputStream
import java.io.ByteArrayOutputStream
import java.io.File
import java.nio.file.Files
import java.util.zip.ZipEntry
import java.util.zip.ZipOutputStream

class SkinStudioTest {
    @get:Rule val folder = TemporaryFolder()
    private val store get() = SkinFiles(folder.root)

    private fun file(path: String, text: String): File = File(folder.root, path).apply {
        parentFile!!.mkdirs()
        writeText(text)
    }

    private fun zip(vararg entries: Pair<String, String>): ByteArray {
        val bytes = ByteArrayOutputStream()
        ZipOutputStream(bytes).use { out ->
            for ((path, text) in entries) {
                out.putNextEntry(ZipEntry(path))
                out.write(text.toByteArray())
                out.closeEntry()
            }
        }
        return bytes.toByteArray()
    }

    private fun load(bytes: ByteArray, apply: (SkinImportPlan) -> Unit = {}) =
        store.importZip(ByteArrayInputStream(bytes), { require(it.has("files")) }, apply)

    @Test fun firstLaunchWithNoPacksStillProvidesACanonicalNativeReadRoot() {
        val compiler = SkinCompiler(store.packs, File(folder.root, "cache")) { _, root, dest ->
            assertTrue(root.isDirectory)
            assertEquals(root, root.canonicalFile)
            File(dest, "atlas.json").writeText("{}")
            File(dest, "atlas.png").writeText("transparent")
        }
        val compiled = compiler.prepare(JSONObject())
        assertTrue(File(compiled, "resolved.json").isFile)
        assertTrue(File(compiled, "anim").isDirectory)
    }

    @Test fun legacyAudioPathsSurviveWrapperRemoval() {
        val imported = load(zip("x/hit/kit/just.wav" to "a", "x/ui/click.ogg" to "b", "x/sfx/hit/c.aac" to "c", "x/sfx/ui/decide.m4a" to "d"))
        val id = imported.ids.single()
        assertEquals(4, imported.files)
        assertEquals("a", skinAsset(store.packs, "$id#hit/kit/just.wav")?.readText())
        assertEquals("b", skinAsset(store.packs, "$id#ui/click.ogg")?.readText())
        assertEquals("c", skinAsset(store.packs, "$id#sfx/hit/c.aac")?.readText())
        assertEquals("d", skinAsset(store.packs, "$id#sfx/ui/decide.m4a")?.readText())
    }

    @Test fun legacyMigrationResumesAfterCopyAndNeverMutatesOriginal() {
        val original = file("skin/ui/base.png", "original")
        file("skin/custom/edit.txt", "keep me")
        val settings = JSONObject().put("noteSizeSteps", -1)
        val first = store.migrate(settings)
        assertEquals("legacy-imported", first.getString("base"))
        assertEquals(-1, first.getJSONObject("legacy_settings").getInt("noteSizeSteps"))
        assertFalse(store.current.exists())
        assertEquals(first.toString(), store.migrate(settings).toString())
        val copy = File(store.packs, "legacy-imported/ui/base.png")
        assertEquals(original.readText(), copy.readText())
        assertEquals("keep me", File(store.packs, "legacy-imported/custom/edit.txt").readText())
        store.current.atomicJson(first)
        copy.writeText("edited")
        assertEquals("original", original.readText())
        assertEquals(first.toString(), store.migrate(JSONObject()).toString())
        assertEquals("edited", copy.readText())
    }

    @Test fun installationFailureRollsBackNativeAndDoesNotAdvanceTheProfile() {
        val old = folder.newFolder("old")
        val next = folder.newFolder("new")
        val a = JSONObject().put("base", "a")
        val b = JSONObject().put("base", "b")
        store.current.atomicJson(a)
        val calls = mutableListOf<File>()
        assertTrue(runCatching {
            store.activate(b, next, old) { calls.add(it); check(it != next); "ok" }
        }.isFailure)
        assertEquals(listOf(next, old), calls)
        assertEquals("a", store.current.skinJson().getString("base"))
        store.activate(b, next, old) { "ok" }
        assertEquals("b", store.current.skinJson().getString("base"))
        assertEquals("a", store.previous.skinJson().getString("base"))
    }

    @Test fun wrappedV1AndV2CanCoexistAndConflictsNeverOverwrite() {
        val v1 = load(zip("skin/ui/play.png" to "first"))
        val json = """{"id":"demo","schema_version":2}"""
        val modern = zip("a/skin.json" to json, "a/sprites/tap.png" to "second")
        assertEquals("demo", load(modern).ids.single())
        assertEquals("demo", load(modern).ids.single())
        assertTrue(runCatching { load(zip("skin.json" to json, "sprites/tap.png" to "third")) }.isFailure)
        assertEquals("first", skinAsset(store.packs, "${v1.ids.single()}#ui/play.png")?.readText())
        assertEquals("second", skinAsset(store.packs, "demo#sprites/tap.png")?.readText())
        assertTrue(runCatching { load(zip("ui/play.png" to "bad")) { error("compiler") } }.isFailure)
        assertEquals(2, store.packs.list()!!.size)
    }

    @Test fun rejectsTraversalDuplicateEntriesCorruptionAndUnsafeReferences() {
        for (path in listOf("../evil.png", "foo/../../evil.png", "C:/ui/x.png", "/ui/x.png", "ui\\x.png", "./ui/a.png", "ui//x.png")) {
            assertTrue(path, runCatching { load(zip("ui/ok.png" to "ok", path to "bad")) }.isFailure)
        }
        assertTrue(runCatching { load(zip("ui/x.png" to "a", "ui/X.png" to "b")) }.isFailure)
        val oversized = zip("ui/oversized.png" to "abc")
        val central = oversized.indices.first { i -> oversized[i] == 0x50.toByte() && oversized[i + 1] == 0x4b.toByte() && oversized[i + 2] == 1.toByte() }
        oversized[central + 27] = 8 // uncompressed size in the central directory > 96 MiB
        assertTrue(runCatching { load(oversized) }.isFailure)
        val deep = "{".repeat(128) + "}".repeat(128)
        assertTrue(runCatching { load(zip("skin.json" to deep)) }.isFailure)
        val broken = zip("ui/ok.png" to "ok").dropLast(15).toByteArray()
        assertTrue(runCatching { load(broken) }.isFailure)
        assertFalse(File(folder.root, "evil.png").exists())
        assertTrue(store.packs.list().isNullOrEmpty())
        file("skins/b/ui/a.png", "b")
        assertNull(skinAsset(store.packs, "a#../b/ui/a.png"))
        assertNull(skinAsset(store.packs, "../skins/b#ui/a.png"))
        assertNull(skinAsset(store.packs, "builtin#default"))
    }

    @Test fun scopedPresetDoesNotTouchUnselectedSlotsThemeOrLayouts() {
        assertEquals(8, skinGroups.size)
        assertEquals(28, skinSlots.size)
        val current = JSONObject("""{"slots":{"note.tap":"a#t","stage.panel":"b#p"},"params":{"note.tap":{"scale":2},"stage.panel":{"alpha":0.6}},"theme":"a#theme.json","layouts":{"ready":"a#ready.json"}}""")
        val preset = JSONObject("""{"slots":{"note.tap":"c#t"},"layouts":{"result":"c#r.json"}}""")
        val changed = applySkinScope(current, preset, setOf("note.tap"))
        assertEquals("c#t", changed.skinMap("slots").getString("note.tap"))
        assertEquals("b#p", changed.skinMap("slots").getString("stage.panel"))
        assertEquals(0.6, changed.skinMap("params").skinMap("stage.panel").getDouble("alpha"), 0.0001)
        assertFalse(changed.skinMap("params").has("note.tap"))
        assertEquals("a#theme.json", changed.getString("theme"))
        assertEquals("a#ready.json", changed.skinMap("layouts").getString("ready"))
        assertEquals("a#t", current.skinMap("slots").getString("note.tap"))
        assertFalse(applySkinScope(current, preset, setOf("ui.chrome")).has("theme"))
    }

    @Test fun exportRoundTripIncludesOnlySelectedPacksOrConfigAlone() {
        file("skins/a/ui/a.png", "a")
        file("skins/b/ui/b.png", "b")
        file("skins/c/ui/c.png", "c")
        val profile = JSONObject("""{"slots":{"ui.chrome":"a#main"},"theme":"b#theme.json"}""")
        val preset = skinPreset("My mix", profile)
        for (assets in listOf(false, true)) {
            val bytes = ByteArrayOutputStream()
            store.export(bytes, preset, assets)
            val target = SkinFiles(folder.newFolder())
            val imported = target.importZip(bytes.toByteArray().inputStream(), {}, {})
            assertEquals(if (assets) setOf("a", "b") else emptySet(), imported.ids.toSet())
            assertEquals("My mix", imported.preset!!.getString("name"))
            assertEquals("a#main", imported.preset.getJSONObject("profile").skinMap("slots").getString("ui.chrome"))
            assertFalse(File(target.packs, "c").exists())
        }
    }

    @Test fun compositeCacheTracksSelectedBytesAndSeparatesSameNamedArchives() {
        val source = file("skins/a/sprites/tap.png", "aa")
        file("skins/b/ui/t.png", "icon")
        for (id in listOf("a", "b")) {
            file("skins/$id/anim/shared.anim.json", "{}")
            file("skins/$id/anim/textures/shared/p.png", id)
        }
        val unused = file("skins/b/anim/unused.anim.json", "{}")
        val resolved = JSONObject("""{"sprites":{"tap_local":{"pack":"a","src":"sprites/tap.png"}},"components":{"hud.style":{"pack":"a","legacy_archive":"shared"}},"animations":{"Hit":{"archive":"shared","pack":"b","scene":"hit"}},"ui":{"button":"b#ui/t.png"}}""")
        var builds = 0
        val compiler = SkinCompiler(store.packs, File(folder.root, "cache")) { _, _, dest ->
            builds++
            File(dest, "atlas.json").writeText("{}")
            File(dest, "atlas.png").writeText("compiled")
        }
        val first = compiler.prepare(resolved)
        assertEquals("icon", File(first, "ui/button.png").readText())
        assertEquals("a", File(first, "anim/a/textures/shared/p.png").readText())
        assertEquals("b", File(first, "anim/b/textures/shared/p.png").readText())
        assertFalse(File(first, "anim/b/unused.anim.json").exists())
        assertEquals("hit", File(first, "resolved.json").skinJson().skinMap("animations").skinMap("Hit").getString("scene"))
        unused.writeText("unused changed")
        assertEquals(first, compiler.prepare(resolved))
        assertEquals(1, builds)
        val timestamp = source.lastModified()
        source.writeText("bb")
        source.setLastModified(timestamp)
        val second = compiler.prepare(resolved)
        assertNotEquals(first, second)
        repeat(5) { compiler.prepare(resolved.put("params", it)) }
        compiler.prune(second, first)
        assertEquals(4, first.parentFile!!.list()!!.size)
        assertTrue(first.exists() && second.exists())
    }

    @Test fun presetDependenciesIncludeOpponentOnlyPacksAndExcludeBuiltins() {
        val profile = JSONObject("""{
            "slots":{"fx.hit":"a#red","stage.frame":"builtin#none"},
            "params":{"fx.hit":{"opponent_ref":"b#blue"}},
            "theme":"c#theme.json","layouts":{"ready":"d#ready.json","select":"builtin#default"}
        }""")
        assertEquals(setOf("a", "b", "c", "d"), referencedPacks(profile))
        val reset = applySkinScope(profile, JSONObject(), setOf("fx.hit"))
        assertEquals(setOf("c", "d"), referencedPacks(reset))
    }

    @Test fun previewReadsExclusiveFrameEndsFromTheResolvedSheets() {
        val preview = SkinPreview(JSONObject("""{"components":{"fx.hit":{"effect":{
            "engine":"spritesheet","per_side":{
                "local":{"grid":[12,6],"frames":[0,24]},"opponent":{"grid":[4,4],"frames":[2,9]}
            }
        }}}}"""))
        assertEquals(23, preview.lower!!.frame(1f))
        assertEquals(2, preview.upper!!.frame(0f))
        assertEquals(8, preview.upper.frame(1f))
    }

    @Test fun looseImageCreatesAnIdempotentV2MicroPackAndRollsBackOnFailure() {
        val input = "sample".toByteArray()
        repeat(2) {
            store.importImage(input.inputStream(), "note.tap", { "png" }) { ref ->
                val pack = ref.substringBefore('#')
                val manifest = store.descriptor(File(store.packs, pack)).getJSONObject("manifest")
                assertEquals(2, manifest.getInt("schema_version"))
                val sprites = manifest.skinItems("components").single().skinMap("sprites")
                assertEquals("image.png", sprites.skinMap("tap_opponent").getString("src"))
            }
        }
        assertTrue(runCatching { store.importImage(input.inputStream(), "stage.backdrop", { "png" }) { error("bad") } }.isFailure)
        assertEquals(1, store.packs.list()!!.size)
    }

    @Test fun stickerPackAndTextSurviveSaveAndPresetExportAcrossOrientations() {
        val png = ByteArrayOutputStream().also {
            val image = java.awt.image.BufferedImage(2, 2, java.awt.image.BufferedImage.TYPE_INT_ARGB)
            image.setRGB(1, 0, 0xff225588.toInt())
            javax.imageio.ImageIO.write(image, "png", it)
        }.toByteArray()
        val local = store.importImage(png.inputStream(), "ui.chrome", { "png" }) {}
        assertTrue(local.endsWith("#image.png"))
        file("skins/pack/ui/stamp.png", "").writeBytes(png)
        file("skins/unrelated/ui/other.jpg", "unused")
        val installed = "pack#ui/stamp.png"
        assertEquals(setOf(local, installed), store.stickerChoices().toSet())
        val text = StudioSpec(props = """{"text":"RB"}""")
        val variants = JSONObject()
        for ((orientation, ref) in studioProfiles("select").zip(listOf(local, installed))) {
            val props = JSONObject().put("image", ref).put("text", "overlay")
            val plan = StudioPlan(mapOf("custom_widget:1" to text, "custom_widget:2" to StudioSpec(props = props.toString())))
            val scene = StudioScene(orientation, studioLayoutFile(folder.root, orientation, ""), plan)
            assertTrue(scene.save())
            val restored = StudioPlan.read(scene.file.readText(), orientation)
            assertEquals(text, restored["custom_widget:1"])
            val sticker = JSONObject(restored["custom_widget:2"].props)
            assertEquals(ref, sticker.stickerRef())
            assertEquals("overlay", sticker.getString("text"))
            variants.put(orientation, restored.json())
        }
        val bundle = JSONObject().put("profiles", variants)
        val profile = JSONObject().put("layout_snapshots", JSONObject().put("select", bundle))
            .put("layouts", JSONObject().put("select", "builtin#snapshot-test"))
        val ids = setOf(local.substringBefore('#'), "pack")
        assertEquals(ids, referencedPacks(profile))
        assertEquals(emptySet<String>(), referencedPacks(applySkinScope(profile, JSONObject(), setOf("hud.layout"))))
        for (include in listOf(false, true)) {
            val bytes = ByteArrayOutputStream()
            store.export(bytes, skinPreset("stickers", profile), include)
            val target = SkinFiles(folder.newFolder())
            val result = target.importZip(bytes.toByteArray().inputStream(), {}, {})
            assertEquals(if (include) ids else emptySet(), result.ids.toSet())
            assertEquals(ids, referencedPacks(result.preset!!.getJSONObject("profile")))
            if (include) for (ref in listOf(local, installed)) assertArrayEquals(png, skinAsset(target.packs, ref)!!.readBytes())
        }
    }

    @Test fun stickerReferencesRejectLinksTraversalAndOversizedOrUnsupportedFiles() {
        for (ref in listOf("https://host/x.png", "content://image", "p#../x.png", "p#x.png#more", "p#https://x.png", "p#x.jpg")) {
            assertNull(ref, JSONObject().put("image", ref).stickerRef())
        }
        file("skins/art/valid.WEBP", "sample")
        val large = file("skins/art/large.png", "")
        java.io.RandomAccessFile(large, "rw").use { it.setLength(SKIN_IMAGE_LIMIT + 1L) }
        assertEquals(listOf("art#valid.WEBP"), store.stickerChoices())
        assertTrue(runCatching {
            large.inputStream().use { store.importImage(it, "ui.chrome", { "png" }) {} }
        }.exceptionOrNull() is IllegalArgumentException)
        assertEquals(listOf("art"), store.packs.list()!!.toList())
    }

    @Test fun tokenDefaultsAndAsymmetricNineSlice() {
        val tokens = SkinTokens(JSONObject("""{"colors":{"surface_deep":"#112233"},"card_corner_dp":13,"panel_alpha":4,"nine_slice":{"ui/x.png":[5,7,3,2],"bad":[1,-1,3,4]}}"""))
        assertEquals(Color(0xff112233), tokens.color("surface_deep", Color.Black))
        assertEquals(Color.Blue, tokens.color("missing", Color.Blue))
        assertEquals(13.dp, tokens.cardCorner)
        assertEquals(1f, tokens.panelAlpha)
        assertEquals(SkinSlice(5, 7, 3, 2), tokens.slices["x"])
        assertFalse(tokens.slices.containsKey("bad"))
        assertArrayEquals(intArrayOf(0, 5, 17, 20), sliceCuts(20, 5, 3))
        assertArrayEquals(intArrayOf(0, 3, 3, 4), sliceCuts(4, 5, 3))
    }

    @Test fun bundledPacksAreExcludedFromDependenciesRejectedOnImportAndResolvedByCompiler() {
        val profile = JSONObject("""{"slots":{"note.tap":"builtin-bar#tap","stage.backdrop":"custom#sky"}}""")
        assertEquals(setOf("custom"), referencedPacks(profile))
        assertTrue(runCatching {
            load(zip("skin.json" to """{"id":"builtin-bar","schema_version":2}""", "atlas.png" to "bad"))
        }.isFailure)

        val bundledRoot = folder.newFolder("bundled")
        File(bundledRoot, "builtin-bar/atlas.png").apply {
            parentFile!!.mkdirs()
            writeText("bar-pixels")
        }
        val resolved = JSONObject("""{"sprites":{"tap_local":{"pack":"builtin-bar","src":"atlas.png"}}}""")
        val compiler = SkinCompiler(store.packs, File(folder.root, "cache-bundled"), bundledRoot) { _, _, dest ->
            File(dest, "atlas.json").writeText("{}")
            File(dest, "atlas.png").writeText("compiled-bar")
        }
        val out = compiler.prepare(resolved)
        assertEquals("compiled-bar", File(out, "atlas.png").readText())
    }

    @Test fun previewMetricsPreserveNonSquareBarLogicalAspectRatio() {
        val preview = SkinPreview(JSONObject("""{
            "components": {
                "note.tap": {
                    "sprites": {
                        "tap_local": {"src": "atlas.png", "rect": [0, 0, 144, 56], "dpi_scale": 2}
                    }
                },
                "note.modifiers": {
                    "sprites": {
                        "douji_ring": {"src": "atlas.png", "rect": [0, 56, 196, 96], "dpi_scale": 2}
                    }
                },
                "note.slide_wide": {
                    "sprites": {
                        "wide_small_local": {"src": "atlas.png", "rect": [0, 152, 480, 88], "dpi_scale": 2}
                    }
                }
            }
        }"""))
        val tap = requireNotNull(preview.metrics["tap_local"])
        assertEquals(1f, tap.width, 0.001f)
        assertEquals(28f / 72f, tap.height, 0.001f)
        val douji = requireNotNull(preview.metrics["douji_ring"])
        assertEquals(98f / 102f, douji.width, 0.001f)
        assertEquals(48f / 102f, douji.height, 0.001f)
        val wide = requireNotNull(preview.metrics["wide_small_local"])
        assertEquals(1f, wide.width, 0.001f)
        assertEquals(44f / 72f, wide.height, 0.001f)
    }

    @Test fun visualSlotPreviewRolePriorityAndFallback() {
        assertEquals("tap_local", pickSlotPreviewRole("note.tap", setOf("gold_local", "tap_local")))
        assertEquals("tap_opponent", pickSlotPreviewRole("note.tap", setOf("gold_local", "tap_opponent")))
        assertEquals("gold_local", pickSlotPreviewRole("note.tap", setOf("gold_local")))
        assertEquals("long_head_local", pickSlotPreviewRole("note.hold", setOf("long_tail_local", "long_head_local")))
        assertEquals("swich_on", pickSlotPreviewRole("note.switch_long", setOf("swich_on")))
        assertEquals("switch_head_on", pickSlotPreviewRole("note.switch_long", setOf("switch_head_on", "swich_on")))
        assertEquals("eff_douji_normal", pickSlotPreviewRole("note.modifiers", setOf("douji_ring_classic", "eff_douji_normal")))
        assertEquals("douji_ring_classic", pickSlotPreviewRole("note.modifiers", setOf("douji_ring_classic", "chain_local")))
        assertEquals("top_assist_bg", pickSlotPreviewRole("stage.guides", setOf("sub_line", "top_assist_bg")))
        assertEquals("hud_digits", pickSlotPreviewRole("hud.style", setOf("hud_labels", "hud_digits")))
        assertEquals("danger_font", pickSlotPreviewRole("fx.milestone", setOf("fullcombo_text_00", "danger_font")))
        assertEquals("first", pickSlotPreviewRole("unknown.slot", linkedSetOf("first", "second")))
        assertEquals("fallback", pickSlotPreviewRole("note.tap", linkedSetOf("fallback", "other")))
        assertNull(pickSlotPreviewRole("note.tap", emptySet()))
        assertTrue(isVisualSkinSlot("note.tap"))
        assertTrue(isVisualSkinSlot("ui.chrome"))
        assertFalse(isVisualSkinSlot("audio.hit_tap"))
        assertFalse(isVisualSkinSlot("hud.layout"))
    }

    @Test fun previewSheetCellRectPicksMiddleFrameAcrossGrids() {
        assertArrayEquals(intArrayOf(144, 76, 72, 76), previewSheetCellRect(720, 228, 10, 3, 0, 30))
        assertArrayEquals(intArrayOf(504, 106, 84, 106), previewSheetCellRect(840, 424, 10, 4, 0, 40))
        assertArrayEquals(intArrayOf(40, 0, 20, 25), previewSheetCellRect(100, 50, 5, 2, 1, 5))
        assertArrayEquals(intArrayOf(150, 0, 50, 50), previewSheetCellRect(200, 100, 4, 2, 3, 4))
        assertArrayEquals(intArrayOf(80, 0, 20, 25), previewSheetCellRect(100, 50, 5, 2, 0, 10))
    }

    @Test fun installedStageArchiveIgnoresLegacyFallbackWhenComponentHasNoArchive() {
        assertEquals("gmparts_00", SkinStudio.resolvedStageArchive(JSONObject().put("legacy_archive", "gmparts_00")))
        assertEquals("clips", SkinStudio.resolvedStageArchive(JSONObject("""{"animations":{"Frame1":{"archive":"clips"}}}""")))
        assertEquals("afp", SkinStudio.resolvedStageArchive(JSONObject("""{"effect":{"engine":"afp","archive":"afp"}}""")))
        assertEquals("", SkinStudio.resolvedStageArchive(JSONObject("""{"effect":{"engine":"none"}}""")))
        assertEquals("", SkinStudio.resolvedStageArchive(JSONObject()))
    }

    @Test fun layeredBackdropResolvesNormalLayerReference() {
        val stringLayer = JSONObject("""{"pack":"sky","backdrop":{"engine":"layered_image","normal":"bg.png"}}""")
        assertEquals("sky#bg.png", SkinStudio.backdropImageRef(stringLayer))
        val objectLayer = JSONObject("""{"pack":"sky","backdrop":{"engine":"layered_image","normal":{"src":"bg.png"}}}""")
        assertEquals("sky#bg.png", SkinStudio.backdropImageRef(objectLayer))
        assertNull(SkinStudio.backdropImageRef(JSONObject("""{"pack":"sky","backdrop":{"engine":"layered_image"}}""")))
        assertNull(SkinStudio.backdropImageRef(JSONObject("""{"pack":"sky","effect":{"engine":"afp"}}""")))
        assertNull(SkinStudio.backdropImageRef(null))
    }

    @Test fun symlinkedRootAliasListsDescribesAndImportsPacks() {
        val real = folder.newFolder("real")
        val alias = File(folder.root, "alias")
        Files.createSymbolicLink(alias.toPath(), real.toPath())
        val pack = File(alias, "skins/builtin-bar")
        File(real, "skins/builtin-bar/skin.json").apply {
            parentFile!!.mkdirs()
            writeText("""{"id":"builtin-bar","schema_version":2}""")
        }
        File(real, "skins/builtin-bar/atlas.png").writeText("pixels")

        val listed = pack.skinFiles()
        assertEquals(listOf("atlas.png", "skin.json"), listed.map { it.relativeTo(pack).path })
        assertTrue(listed.all { it.path.startsWith(alias.path) })
        assertEquals("builtin-bar", SkinFiles(alias).descriptor(pack).getString("id"))

        val store = SkinFiles(alias)
        val imported = store.importZip(
            ByteArrayInputStream(zip(
                "skin.json" to """{"id":"demo","schema_version":2}""",
                "sprites/tap.png" to "pixels",
            )),
            validate = {},
            activate = {},
        )
        assertEquals(listOf("demo"), imported.ids)
        val importedPack = File(store.packs, "demo")
        assertTrue(importedPack.path.startsWith(alias.path))
        assertEquals("pixels", skinAsset(store.packs, "demo#sprites/tap.png")?.readText())
        assertEquals("demo", store.descriptor(importedPack).getString("id"))
    }

    @Test fun skinFilesRejectsSymlinksEscapingTheBase() {
        val pack = folder.newFolder("escape-dir-pack")
        File(pack, "ok.png").writeText("ok")
        val outside = folder.newFolder("outside")
        File(outside, "secret.png").writeText("secret")
        Files.createSymbolicLink(File(pack, "escape").toPath(), outside.toPath())
        assertTrue(runCatching { pack.skinFiles() }.isFailure)
    }

    @Test fun skinFilesRejectsFileSymlinksPointingOutsideTheBase() {
        val pack = folder.newFolder("escape-file-pack")
        File(pack, "ok.png").writeText("ok")
        val outside = File(folder.root, "secret.png").apply { writeText("secret") }
        Files.createSymbolicLink(File(pack, "escape.png").toPath(), outside.toPath())
        assertTrue(runCatching { pack.skinFiles() }.isFailure)
    }
}
