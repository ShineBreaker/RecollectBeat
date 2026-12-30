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
        val quads = JSONArray(hudUnderQuadsJson(scene, 0f))
        val ids = (0 until quads.length()).map { quads.getJSONObject(it).getInt("id") }.toSet()
        assertEquals(setOf(scene.underId("score")), ids)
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
