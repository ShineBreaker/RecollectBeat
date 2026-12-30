package io.recollectbeat.player

import org.json.JSONObject

internal fun studioPresetNames(screen: String) = when (screen) {
    "gameplay" -> listOf("Clean Wings", "Arcade Classic", "Competitive Minimal", "Data Monitor")
    "select" -> listOf("Modern Studio", "Arcade 6th Classic", "Compact List")
    "ready" -> listOf("Modern Console", "Arcade Compact")
    else -> listOf("Modern Dashboard", "Arcade Reflesia", "Share Card Focus")
}

/** Fractions are relative to the safe rectangle. Unmentioned slots retain the page's measured layout. */
internal fun studioPreset(profile: String, index: Int): StudioPlan {
    if (index == 0) return StudioPlan()
    val screen = profile.substringBefore('.')
    val wide = profile.endsWith("landscape")
    val specs = mutableMapOf<String, StudioSpec>()
    fun box(id: String, x: Float, y: Float, w: Float, h: Float, z: Int = 0) {
        specs[id] = StudioSpec(anchor = 0, dx = x, dy = y, fractional = true, width = w, height = h, relativeSize = true, z = z)
    }
    fun pin(id: String, anchor: Int, x: Float = 0f, y: Float = 0f, scale: Float = 1f, field: Boolean = false) {
        specs[id] = StudioSpec(anchor, anchor, field, x, y, sx = scale, sy = scale)
    }
    fun hide(vararg ids: String) = ids.forEach { specs[it] = StudioSpec(visible = false) }
    when (screen) {
        "gameplay" -> when (index) {
            1 -> {
                // Coordinates in the same 768×1360 reference frame as the HUD's classic slots.
                fun arcade(id: String, y: Float, w: Float, h: Float) {
                    specs[id] = StudioSpec(anchor = 1, origin = 4, field = true, dy = y, width = w, height = h,
                        props = """{"style":"arcade_bitmap"}""")
                }
                arcade("score", 613f, 320f, 80f)
                arcade("rival_score", 526f, 320f, 80f)
                arcade("combo", 751f, 340f, 140f)
                arcade("rival_combo", 290f, 160f, 60f)
                arcade("just_reflec_gauge", 919f, 500f, 36f)
                arcade("rival_jr_gauge", 360f, 500f, 36f)
                arcade("clear_life_gauge", 973f, 500f, 60f)
            }
            2 -> {
                val keep = setOf("combo", "timing_error_bar", "song_progress", "controls_bar", "judgement_caption_anchor")
                for (id in studioScreens.getValue(screen) - keep) hide(id)
                pin("combo", if (wide) 5 else 4, if (wide) -16f else 0f)
                pin("song_progress", 1)
                specs["song_progress"] = specs.getValue("song_progress").copy(alpha = 0.55f)
                pin("timing_error_bar", 7, y = -6f)
                for (id in listOf("combo", "timing_error_bar")) {
                    specs[id] = specs.getValue(id).copy(props = """{"style":"minimal","enabled":true}""")
                }
            }
            3 -> {
                pin("debug_perf", 0, 6f, 48f)
                pin("timing_text", 8, -8f, -40f)
                pin("timing_error_bar", 7, y = -6f)
                pin("judge_counts", 3, 6f, 0f, 0.92f)
                for (id in specs.keys.toList()) specs[id] = specs.getValue(id).copy(props = """{"enabled":true}""")
            }
        }
        "select" -> {
            hide("brand_header")
            pin("settings_button", 2, -4f, 4f)
            if (wide) {
                box("command_bar", 0.01f, 0.01f, 0.78f, 0.12f)
                box("difficulty_rail", 0.01f, 0.15f, 0.98f, 0.11f)
                val split = if (index == 1) 0.42f else 0.34f
                box("detail_panel", 0.01f, 0.28f, split - 0.02f, 0.7f)
                box("song_grid", split, 0.28f, 0.99f - split, 0.71f)
            } else {
                box("command_bar", 0.01f, 0.075f, 0.98f, 0.075f)
                box("difficulty_rail", 0.01f, 0.16f, 0.98f, 0.065f)
                val split = if (index == 1) 0.50f else 0.42f
                box("detail_panel", 0.02f, 0.24f, 0.96f, split - 0.25f)
                box("song_grid", 0.02f, split, 0.96f, 0.99f - split)
            }
            if (index == 2) specs["song_grid"] = specs.getValue("song_grid").copy(props = JSONObject().put("compact", true).toString())
        }
        "ready" -> {
            hide("mod_summary_bar", "skip_ready_toggle")
            if (wide) {
                box("song_hero", 0.02f, 0.08f, 0.32f, 0.27f)
                box("action_buttons", 0.02f, 0.76f, 0.32f, 0.18f)
            } else {
                box("song_hero", 0.06f, 0.025f, 0.88f, 0.115f)
                box("tab_panel", 0.06f, 0.16f, 0.88f, 0.08f)
                box("action_buttons", 0.06f, 0.88f, 0.88f, 0.10f, 10)
            }
        }
        "result" -> {
            if (wide && index == 1) {
                box("song_banner", 0.03f, 0.17f, 0.39f, 0.26f)
                box("score_card", 0.03f, 0.46f, 0.39f, 0.32f)
                box("analysis_dashboard", 0.45f, 0.16f, 0.53f, 0.81f)
                box("action_buttons", 0.03f, 0.82f, 0.39f, 0.15f)
            } else if (index == 1) {
                pin("score_card", 3, 6f, 8f, 0.93f)
                pin("rival_score_card", 5, -6f, 8f, 0.93f)
            } else {
                hide("rival_score_card", "timing_summary_card", "skill_collection_card")
                if (wide) {
                    hide("analysis_dashboard")
                    box("song_banner", 0.12f, 0.19f, 0.37f, 0.4f)
                    box("score_card", 0.52f, 0.2f, 0.4f, 0.49f)
                    box("action_buttons", 0.29f, 0.8f, 0.42f, 0.15f)
                } else pin("score_card", 4, y = 44f, scale = 1.16f)
            }
        }
    }
    val normalized = if (screen == "gameplay") specs.mapValues { (id, spec) ->
        spec.copy(behindNotes = studioDefaultBehindNotes(id))
    } else specs
    return StudioPlan(normalized, index)
}
