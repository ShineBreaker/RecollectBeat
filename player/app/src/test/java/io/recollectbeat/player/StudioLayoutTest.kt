package io.recollectbeat.player

import androidx.compose.ui.geometry.Offset
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Test
import java.io.File

class StudioLayoutTest {
    private val screen = StudioRect(12f, 20f, 360f, 680f)
    private val widget = StudioRect(100f, 160f, 80f, 40f)

    @Test fun profilesAndPackReferencesNeverShareAnOverride() {
        val profiles = studioScreens.keys.flatMap(::studioProfiles)
        assertEquals(9, profiles.toSet().size)
        val root = File("test-data")
        val refs = listOf("", "pack#portrait.json", "other#portrait.json", "../../unsafe")
        val files = profiles.flatMap { p -> refs.map { studioLayoutFile(root, p, it) } }
        assertEquals(36, files.toSet().size)
        assertTrue(files.all { it.parentFile == File(root, "layouts") })
        assertTrue(runCatching { studioLayoutFile(root, "../select.portrait", "") }.isFailure)
    }

    @Test fun presetsAreDistinctAndSurviveStorageForEveryAspect() {
        for ((target, count) in mapOf("gameplay" to 4, "select" to 3, "ready" to 2, "result" to 3)) {
            for (p in studioProfiles(target)) {
                val plans = studioPresetNames(target).indices.map { studioPreset(p, it) }
                assertEquals(count, plans.map { it.entries }.distinct().size)
                assertTrue(plans.first().entries.isEmpty())
                for (plan in plans) {
                    val restored = StudioPlan.read(plan.json().toString(), p)
                    assertEquals(plan.entries.keys, restored.entries.keys)
                    assertEquals(plan.preset, restored.preset)
                    assertTrue(studioCritical.all { restored[it].visible && restored[it].alpha >= 0.15f })
                    for ((id, spec) in plan.entries) {
                        assertEquals(spec.copy(props = "{}"), restored[id].copy(props = "{}"))
                        val expected = JSONObject(spec.props)
                        val actual = JSONObject(restored[id].props)
                        assertEquals(expected.length(), actual.length())
                        expected.keys().forEach { assertEquals(expected[it], actual[it]) }
                    }
                }
            }
        }
    }

    @Test fun malformedOrHiddenActionsCannotDisableNavigation() {
        val pack = """{"profiles":{"select.landscape":{"widgets":[
            {"type":"settings_button","instance_id":"btn_1","alpha":0,"visible":false,"scale":[0,-4]},
            {"type":"song_grid","locked":true,"anchor":"bottom_center","origin":"center","offset":[0,-12],"size_unit":"fraction_of_safe","size":[0.9,0.5]},
            {"type":"unknown"},{"type":"brand_header","visible":false},
            {"type":"custom_widget","instance_id":"a"},{"type":"custom_widget","instance_id":"b"}
        ]}}}"""
        assertTrue(StudioPlan.read(pack, "select.portrait").entries.isEmpty())
        val p = StudioPlan.read(pack, "select.landscape")
        assertEquals(5, p.entries.size)
        assertTrue(p["settings_button"].visible)
        assertEquals(0.15f, p["settings_button"].alpha)
        assertEquals(0.1f, p["settings_button"].sx)
        assertFalse(p["brand_header"].visible)
        assertTrue(p["song_grid"].locked && p["song_grid"].relativeSize)
        assertEquals(7, p["song_grid"].anchor)
        assertEquals(4, p["song_grid"].origin)
        assertEquals(p, StudioPlan.read(p.json().toString(), "select.landscape"))
    }

    @Test fun changingAnchorAndOriginPreservesScreenPosition() {
        for (field in listOf(false, true)) {
            val space = if (field) screen.field() else screen
            for (a in studioAnchors.indices) for (o in studioAnchors.indices) {
                val spec = StudioSpec(field = field).at(widget, space, a, o)
                val dx = if (field) spec.dx * space.w / 768 else spec.dx
                val dy = if (field) spec.dy * space.h / 1360 else spec.dy
                assertEquals(widget.x, space.ax(a) + dx - widget.w * (o % 3) / 2, 0.001f)
                assertEquals(widget.y, space.ay(a) + dy - widget.h * (o / 3) / 2, 0.001f)
            }
        }
    }

    @Test fun resizeUsesLocalAxesAndOppositeHandle() {
        val spec = StudioSpec(angle = 90f)
        val drag = Offset(0f, 20f)
        val stretched = resizeStudio(spec, widget, screen, 5, drag, true)
        assertEquals(1.25f, stretched.sx, 0.001f)
        assertEquals(1f, stretched.sy, 0.001f)
        assertEquals(90f, screen.x + stretched.dx, 0.001f)
        assertEquals(170f, screen.y + stretched.dy, 0.001f)
        val scaled = resizeStudio(spec, widget, screen, 5, drag, false)
        assertEquals(scaled.sx, scaled.sy)
        assertTrue(resizeStudio(spec, widget, screen, 5, Offset(0f, -300f), true).sx > 0f)
    }

    @Test fun workshopIncludesEveryRegisteredSlotInsideTheViewport() {
        for (target in studioScreens.keys) {
            for (viewport in listOf(StudioRect(0f, 0f, 360f, 740f), StudioRect(0f, 0f, 760f, 360f))) {
                val slots = studioSamples(target, viewport)
                assertEquals(studioScreens.getValue(target).toSet(), slots.keys)
                for ((id, box) in slots) {
                    assertTrue(id, box.w > 0 && box.h > 0 && box.x >= 0 && box.y >= 0)
                    assertTrue(id, box.x + box.w <= viewport.w && box.y + box.h <= viewport.h)
                }
            }
        }
    }

    @Test fun liveAndWorkshopEditsPersistIndependentlyAndResetAtomically() {
        val root = java.nio.file.Files.createTempDirectory("studio-layouts").toFile()
        try {
            val live = StudioScene("ready.portrait", studioLayoutFile(root, "ready.portrait", ""), StudioPlan())
            val workshop = StudioScene("ready.landscape", studioLayoutFile(root, "ready.landscape", ""), StudioPlan())
            val moved = StudioSpec(anchor = 4, origin = 4, dx = 76f, dy = -18f, angle = 15f)
            live.plan = live.plan.changed("song_hero", moved)
            assertTrue(live.save())
            workshop.safe = StudioRect(0f, 0f, 760f, 360f)
            workshop.samples = studioSamples(workshop.screen, workshop.safe)
            workshop.plan = live.plan
            assertTrue(workshop.save())
            fun read(scene: StudioScene) = StudioPlan.read(scene.file.readText(), scene.profile)
            assertEquals(moved, read(live)["song_hero"])
            assertEquals(moved.copy(fractional = true, dx = 0.1f, dy = -0.05f), read(workshop)["song_hero"])
            live.plan = StudioPlan()
            assertTrue(live.save())
            assertEquals(StudioPlan(), read(live))
            assertEquals(2, File(root, "layouts").listFiles()!!.size)
        } finally {
            root.deleteRecursively()
        }
    }

    @Test fun batchAlignmentAndDistributionUseSolvedBoundsAndIndividualAnchorSpaces() {
        val boxes = mapOf(
            "combo" to StudioRect(240f, 260f, 20f, 50f),
            "score" to StudioRect(20f, 40f, 40f, 30f),
            "song_info" to StudioRect(90f, 110f, 60f, 20f),
            "controls_bar" to StudioRect(0f, 0f, 360f, 680f),
            "debug_perf" to widget,
        )
        val field = screen.field()
        val middle = StudioSpec(anchor = 4, origin = 8, field = true, angle = 30f, alpha = 0.6f)
        val before = StudioPlan(mapOf(
            "controls_bar" to StudioSpec(locked = true), "debug_perf" to StudioSpec(visible = false),
            "song_info" to middle.at(boxes.getValue("song_info"), field),
        ))
        val scene = StudioScene("gameplay.portrait", File("unused"), before)
        scene.safe = screen
        scene.field = field
        scene.samples = boxes
        val editor = Blueprint(scene)
        editor.toggleMulti()
        boxes.keys.forEach(editor::select)
        assertEquals(setOf("combo", "score", "song_info"), editor.selection)
        val placements = boxes.mapValues { StudioPlacement(it.value) }
        val expected = mapOf(
            StudioAlignment.Left to (20f to 110f), StudioAlignment.CenterX to (110f to 110f),
            StudioAlignment.Right to (200f to 110f), StudioAlignment.Top to (90f to 40f),
            StudioAlignment.CenterY to (90f to 165f), StudioAlignment.Bottom to (90f to 290f),
            StudioAlignment.DistributeX to (120f to 110f), StudioAlignment.DistributeY to (90f to 155f),
        )
        for ((action, pos) in expected) {
            editor.apply(editor.batch(before, placements, action))
            val after = scene.plan
            assertEquals(middle.at(StudioRect(pos.first, pos.second, 60f, 20f), field), after["song_info"])
            assertEquals(before["controls_bar"], after["controls_bar"])
            if (action.minimum == 3) assertEquals(before.entries.keys, after.entries.keys)
            editor.restore(editor.history.undo(after))
            assertEquals(before, scene.plan)
            assertFalse(editor.history.canUndo)
        }
        editor.select("score")
        assertEquals(before, editor.batch(before, placements, StudioAlignment.DistributeY))
        editor.toggleMulti()
        assertEquals(setOf("song_info"), editor.selection)
    }

    @Test fun groupDragUsesOriginalPlacementsAndNeverMovesHiddenOrLockedWidgets() {
        val before = StudioPlan(mapOf("score" to StudioSpec(locked = true), "debug_perf" to StudioSpec(visible = false)))
        val placements = mapOf(
            "score" to StudioPlacement(widget), "debug_perf" to StudioPlacement(widget),
            "combo" to StudioPlacement(widget), "song_info" to StudioPlacement(widget.copy(x = 150f)),
        )
        val scene = StudioScene("gameplay.portrait", File("unused"), before)
        scene.safe = screen
        val editor = Blueprint(scene)
        repeat(5) { i ->
            scene.plan = before.arrange(placements.keys, placements, screen, screen.field(), delta = Offset(5f * i, -3f * i))
        }
        assertEquals(158f, scene.plan["song_info"].dx)
        // Simulate the shared solver constraining just one of the requested positions.
        editor.finishDrag(before, mapOf(
            "combo" to StudioPlacement(widget.copy(x = 120f, y = 148f)),
            "song_info" to StudioPlacement(widget.copy(x = 165f, y = 148f)),
        ))
        val after = scene.plan
        assertEquals(before["score"], after["score"])
        assertEquals(before["debug_perf"], after["debug_perf"])
        assertEquals(StudioSpec(anchor = 0, dx = 108f, dy = 128f, behindNotes = true), after["combo"])
        assertEquals(StudioSpec(anchor = 0, dx = 153f, dy = 128f, behindNotes = true), after["song_info"])
        assertEquals(before, editor.history.undo(after))
        assertFalse(editor.history.canUndo)
        assertEquals(after, editor.history.redo(before))
    }

    @Test fun historyBoundsAndBranchesWholePlans() {
        val h = StudioHistory()
        var plan = StudioPlan()
        repeat(70) {
            val after = plan.changed("combo", StudioSpec(dx = it + 1f))
            h.record(plan, after)
            plan = after
        }
        repeat(60) { plan = h.undo(plan) }
        assertFalse(h.canUndo)
        assertEquals(20f, plan["combo"].dx)
        plan = h.redo(plan)
        assertEquals(21f, plan["combo"].dx)
        h.record(plan, plan)
        assertTrue(h.canRedo)
        h.record(plan, StudioPlan())
        assertFalse(h.canRedo)
        assertEquals(plan, h.undo(StudioPlan()))
    }

    @Test fun bridgeUsesMeasuredBaseAndPreservesNativeDefaults() {
        val plan = StudioPlan().changed("score", StudioSpec(dx = 2f, angle = 15f))
        val result = studioSolve(plan, screen, screen.field(), mapOf("score" to widget, "combo" to widget), "score", 8) { input ->
            val request = JSONObject(input)
            assertEquals("score", request.getString("snap_id"))
            assertEquals(8, request.getInt("grid"))
            assertEquals(80, request.getJSONArray("widgets").getJSONObject(0).getJSONArray("base").getInt(2))
            """{"widgets":[{"instance_id":"score","x":104,"y":160,"width":80,"height":40,"visible":true,"alpha":1,"z_index":0,"rotation_deg":15,"guide_x":104,"guide_y":null},{"instance_id":"combo"}]}"""
        }
        assertEquals(widget, result.getValue("combo").rect)
        assertEquals(104f, result.getValue("score").guideX)
        assertNull(result.getValue("score").guideY)
        assertEquals(15f, result.getValue("score").angle)
    }

    @Test fun behindNotesRoundTripsOnlyOnGameplayWidgets() {
        val spec = StudioSpec(anchor = 4, origin = 4, sx = 1.2f, behindNotes = true)
        val encoded = spec.encode("score")
        assertEquals(true, encoded.getBoolean("behind_notes"))
        val decoded = StudioSpec.decode(encoded, "score")
        assertEquals(spec, decoded)
        val plain = StudioSpec().encode("combo")
        assertFalse(plain.getBoolean("behind_notes"))
        assertFalse(StudioSpec.decode(plain, "combo").behindNotes)

        val plan = StudioPlan(mapOf("score" to spec))
        val json = plan.json().toString()
        val read = StudioPlan.read(json, "gameplay.portrait")
        assertTrue(read["score"].behindNotes)

        val nonGameplay = StudioPlan(mapOf("song_grid" to spec)).json().toString()
        val select = StudioPlan.read(nonGameplay, "select.portrait")
        assertFalse(select["song_grid"].behindNotes)
    }

    @Test fun gameplayWidgetsDefaultBehindNotesExceptChromeAndNonGameplay() {
        val missing = JSONObject()
        assertTrue(StudioSpec.decode(missing, "score").behindNotes)
        assertTrue(StudioSpec.decode(missing, "custom_widget:logo").behindNotes)
        assertFalse(StudioSpec.decode(missing, "controls_bar").behindNotes)
        assertFalse(StudioSpec.decode(missing, "judgement_caption_anchor").behindNotes)
        assertFalse(StudioSpec.decode(missing, "brand_header", "select").behindNotes)

        val json = JSONObject().put("widgets", JSONArray()
            .put(JSONObject().put("type", "score"))
            .put(JSONObject().put("type", "controls_bar"))
            .put(JSONObject().put("type", "combo").put("behind_notes", false))
            .put(JSONObject().put("type", "custom_widget").put("instance_id", "tag")))
        val play = StudioPlan.read(json.toString(), "gameplay.portrait")
        assertTrue(play["score"].behindNotes)
        assertFalse(play["controls_bar"].behindNotes)
        assertFalse(play["combo"].behindNotes)
        assertTrue(play["custom_widget:tag"].behindNotes)

        val select = StudioPlan.read(
            JSONObject().put("widgets", JSONArray()
                .put(JSONObject().put("type", "brand_header").put("behind_notes", true))
                .put(JSONObject().put("type", "song_grid").put("behind_notes", true)))
                .toString(),
            "select.portrait",
        )
        assertFalse(select["brand_header"].behindNotes)
        assertFalse(select["song_grid"].behindNotes)

        val scene = StudioScene("gameplay.portrait", File("unused"), StudioPlan())
        assertTrue(scene.behindNotes("score"))
        assertTrue(scene.behindNotes("custom_widget:tag"))
        assertFalse(scene.behindNotes("controls_bar"))
        assertFalse(scene.behindNotes("judgement_caption_anchor"))
        assertFalse(StudioScene("select.portrait", File("unused"), StudioPlan()).behindNotes("brand_header"))

        for (index in studioPresetNames("gameplay").indices) {
            val preset = studioPreset("gameplay.portrait", index)
            for ((id, spec) in preset.entries) {
                assertEquals(id, studioDefaultBehindNotes(id), spec.behindNotes)
            }
        }
    }

    @Test fun defaultGameplayLayoutBuildsUnderQuadsWithoutChrome() {
        val scene = StudioScene("gameplay.portrait", File("unused"), StudioPlan())
        scene.safe = screen
        scene.viewport = StudioRect(0f, 0f, 720f, 1280f)
        scene.samples = mapOf(
            "score" to widget, "controls_bar" to widget, "judgement_caption_anchor" to widget,
        )
        val quads = JSONArray(hudUnderQuadsJson(scene))
        // score 是原生绘制的动态组件，不再占用纹理编号；交互 chrome 与判定字锚点不进这一层。
        assertEquals(1, quads.length())
        val entry = quads.getJSONObject(0)
        assertEquals("score", entry.getString("widget"))
        assertFalse(entry.has("id"))
        assertFalse(entry.has("y") && !entry.has("x"))
    }

    @Test fun nativeWidgetsCarryGeometryPropsAndShareOneOrderedArray() {
        val scene = StudioScene("gameplay.portrait", File("unused"), StudioPlan())
        scene.safe = screen
        scene.viewport = StudioRect(0f, 0f, 720f, 1280f)
        scene.samples = mapOf(
            "combo" to StudioRect(10f, 20f, 200f, 40f),
            "score" to StudioRect(10f, 100f, 200f, 40f),
            "song_info" to StudioRect(10f, 200f, 200f, 30f),
        )
        val quads = JSONArray(hudUnderQuadsJson(
            scene,
            defaultStyle = "modern_glass",
            widgetProps = { id, base -> hudNativeProps(id, base, red = false, wide = true, showTiming = true) },
        ))
        val entries = (0 until quads.length()).map { quads.getJSONObject(it) }
        // 数组顺序即绘制顺序；这里没有自定义 z，所以按 id 排序，静态贴图与原生组件混排。
        assertEquals(3, entries.size)
        assertEquals(listOf("combo", "score"), entries.filter { it.has("widget") }.map { it.getString("widget") })
        assertEquals(scene.underId("song_info"), entries.last().getInt("id"))
        assertFalse(entries.last().has("widget"))

        val combo = entries.first { it.optString("widget") == "combo" }
        assertEquals("modern_glass", combo.getString("style"))
        assertEquals(0.0, combo.getDouble("angle"), 1e-6)
        assertEquals(1.0, combo.getDouble("alpha"), 1e-6)
        assertEquals(200.0 / 720.0, combo.getDouble("w"), 1e-6)
        assertEquals(40.0 / 1280.0, combo.getDouble("h"), 1e-6)
        assertEquals(10.0 / 720.0, combo.getDouble("x"), 1e-6)
        assertEquals(20.0 / 1280.0, combo.getDouble("y"), 1e-6)
        assertEquals(false, combo.getJSONObject("props").getBoolean("red"))

        val score = entries.first { it.getString("widget") == "score" }
        assertEquals("modern_glass", score.getString("style"))
    }

    @Test fun hiddenWidgetsAndDisabledTimingLeaveTheNativeLayer() {
        val scene = StudioScene("gameplay.portrait", File("unused"), StudioPlan())
        scene.safe = screen
        scene.viewport = StudioRect(0f, 0f, 720f, 1280f)
        scene.samples = mapOf("combo" to widget, "timing_error_bar" to widget, "score" to widget)
        val withoutCombo = JSONArray(hudUnderQuadsJson(scene, hidden = setOf("combo")))
        val names = (0 until withoutCombo.length()).map { withoutCombo.getJSONObject(it).getString("widget") }
        assertFalse("combo" in names)
        assertTrue("score" in names)

        val timingOff = JSONArray(hudUnderQuadsJson(
            scene,
            widgetProps = { id, base -> hudNativeProps(id, base, red = true, wide = false, showTiming = false) },
        ))
        val timingNames = (0 until timingOff.length()).map { timingOff.getJSONObject(it).getString("widget") }
        assertFalse("timing_error_bar" in timingNames)
        assertTrue("score" in timingNames)
    }

    @Test fun nativePropsFillRuntimeDefaultsOnlyWhenAbsent() {
        val score = hudNativeProps("score", JSONObject(), red = false, wide = true, showTiming = true)
        assertEquals(false, score.getBoolean("red"))
        val explicit = hudNativeProps("score", JSONObject("""{"red":true}"""), red = false, wide = true, showTiming = true)
        assertEquals(true, explicit.getBoolean("red"))
        val counts = hudNativeProps("judge_counts", JSONObject(), red = true, wide = false, showTiming = true)
        assertEquals(false, counts.getBoolean("vertical"))
        val explicitCounts = hudNativeProps(
            "judge_counts", JSONObject("""{"vertical":true}"""), red = true, wide = false, showTiming = true,
        )
        assertEquals(true, explicitCounts.getBoolean("vertical"))
        val timing = hudNativeProps("timing_text", JSONObject(), red = true, wide = true, showTiming = true)
        assertEquals(true, timing.getBoolean("enabled"))
        // 原生解析严格：脏键与非布尔值不能下发。
        val dirty = hudNativeProps(
            "song_progress",
            JSONObject("""{"shape":"ring","vertical":"yes","unknown":123,"range_ms":80}"""),
            red = true, wide = true, showTiming = true,
        )
        assertEquals("ring", dirty.getString("shape"))
        assertEquals(80, dirty.getInt("range_ms"))
        assertFalse(dirty.has("unknown"))
        assertEquals(true, dirty.getBoolean("vertical"))
    }

    @Test fun nativePropsCarryTheAppLocaleSoLabelsStayLocalized() {
        // 原生内置点阵字体按语言代码出「早/晚/对手/偏差…」，必须跟着应用语言。
        val zh = hudNativeProps(
            "timing_error_bar", JSONObject(), red = true, wide = true, showTiming = true, locale = "zh-CN",
        )
        assertEquals("zh-CN", zh.getString("locale"))
        val ja = hudNativeProps(
            "score", JSONObject(), red = true, wide = false, showTiming = false, locale = "ja",
        )
        assertEquals("ja", ja.getString("locale"))
        // 默认语言是简体中文，未显式传入时也不能退化成英文。
        assertEquals(DEFAULT_LANGUAGE_TAG, hudNativeProps("combo", JSONObject(), true, false, true).getString("locale"))
        // 静态软绘组件不走原生层，下发 locale 只会变成脏键。
        val static = hudNativeProps(
            "song_info", JSONObject(), red = true, wide = true, showTiming = true, locale = "en",
        )
        assertFalse(static.has("locale"))
    }

    @Test fun debugOverlayNeverDefaultsBehindNotes() {
        assertFalse(studioDefaultBehindNotes("debug_perf"))
        assertTrue(studioDefaultBehindNotes("score"))
        assertTrue(studioDefaultBehindNotes("song_info"))
        assertTrue(studioDefaultBehindNotes("active_mods"))
        assertTrue(studioDefaultBehindNotes("custom_widget:tag"))
        val scene = StudioScene("gameplay.portrait", File("unused"), StudioPlan())
        assertFalse(scene.behindNotes("debug_perf"))
        assertTrue(scene.behindNotes("score"))
    }

    @Test fun everyNativeWidgetIdIsCoveredByTheSet() {
        assertEquals(12, nativeHudWidgets.size)
        for (id in listOf(
            "score", "rival_score", "combo", "rival_combo", "clear_life_gauge", "just_reflec_gauge",
            "rival_jr_gauge", "judge_counts", "accuracy_rank", "song_progress",
            "timing_error_bar", "timing_text",
        )) assertTrue(id, isNativeHudWidget(id))
        assertFalse(isNativeHudWidget("song_info"))
        assertFalse(isNativeHudWidget("active_mods"))
        assertFalse(isNativeHudWidget("custom_widget:x"))
        assertFalse(isNativeHudWidget("debug_perf"))
    }

    @Test fun staticSnapshotPixelsClampToTheUploadLimit() {
        assertEquals(1, staticUnderPixelSize(0f, 3f))
        assertEquals(90, staticUnderPixelSize(30f, 3f))
        assertEquals(2048, staticUnderPixelSize(2000f, 4f))
    }

    @Test fun modBadgesRespectTheVisibleCapAndOverflowPill() {
        val mods = listOf(ModId.EASY, ModId.HARD_ROCK, ModId.HIDDEN, ModId.MUTED)
        val normal = ModBadgePlanner.visible(mods, ramp = false)
        assertEquals(listOf("EZ", "HR", "HD", "+1"), normal.map { it.first })
        val ramp = ModBadgePlanner.visible(mods, ramp = true)
        assertEquals(listOf("EZ", "HR", "+2"), ramp.map { it.first })
        assertTrue(ModBadgePlanner.visible(emptyList(), ramp = false).isEmpty())
    }

    @Test fun defaultGameplayLayoutExposesMeasuredPlacementsForUnderLayer() {
        val scene = StudioScene("gameplay.portrait", File("unused"), StudioPlan())
        scene.safe = screen
        scene.samples = mapOf("score" to widget, "controls_bar" to widget)
        assertEquals(StudioPlacement(widget), scene.placements["score"])
        assertEquals(StudioPlacement(widget), scene.placements["controls_bar"])
        val selectScene = StudioScene("select.portrait", File("unused"), StudioPlan())
        selectScene.samples = mapOf("brand_header" to widget)
        assertTrue(selectScene.placements.isEmpty())
    }
}
