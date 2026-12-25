package io.recollectbeat.player

import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File

class CustomizePreviewMathTest {

    @Test
    fun opponent_opacity_migrates_the_legacy_visibility_preference() {
        assertEquals(100, migratedOpponentOpacity(false, 0, false, legacyVisible = false))
        assertEquals(100, migratedOpponentOpacity(false, 0, true, legacyVisible = true))
        assertEquals(0, migratedOpponentOpacity(false, 0, true, legacyVisible = false))
        assertEquals(70, migratedOpponentOpacity(true, 70, true, legacyVisible = false))
        assertEquals(100, migratedOpponentOpacity(true, 500, true, legacyVisible = true))
        assertEquals(0, migratedOpponentOpacity(true, -10, true, legacyVisible = true))
    }

    @Test
    fun note_scale_uses_phone_profile_only_on_phones() {
        val phoneBase = PlayerSettings.NOTE_SIZE_PHONE_BASE
        assertEquals(phoneBase, PlayerSettings(noteSizeSteps = 0).noteScale(true), 1e-6f)
        assertEquals(phoneBase - 0.3f, PlayerSettings(noteSizeSteps = -3).noteScale(true), 1e-6f)
        assertEquals(phoneBase + 0.2f, PlayerSettings(noteSizeSteps = 2).noteScale(true), 1e-6f)
        assertEquals(96f, 72f * PlayerSettings(noteSizeSteps = 0).noteScale(true), 1e-4f)
        assertEquals(1f, PlayerSettings(noteSizeSteps = 0).noteScale(false), 1e-6f)
        assertEquals(0.7f, PlayerSettings(noteSizeSteps = -3).noteScale(false), 1e-6f)
        assertEquals(1.1f, PlayerSettings(noteSizeSteps = 1).noteScale(false), 1e-6f)
        assertEquals(1.1f, PlayerSettings(noteSizeSteps = 2).noteScale(false), 2e-6f)
        assertEquals(2, PlayerSettings.noteSizeMax(true))
        assertEquals(1, PlayerSettings.noteSizeMax(false))
        assertTrue(PlayerSettings.isPhoneDevice(599))
        assertTrue(!PlayerSettings.isPhoneDevice(600))
    }

    @Test
    fun offset_bar_fraction_maps_bounds_and_clamps() {
        assertEquals(0.0f, offsetBarFraction(-300), 1e-5f)
        assertEquals(0.5f, offsetBarFraction(0), 1e-5f)
        assertEquals(1.0f, offsetBarFraction(300), 1e-5f)
        assertEquals(0.0f, offsetBarFraction(-999), 1e-5f)
        assertEquals(1.0f, offsetBarFraction(999), 1e-5f)
        assertEquals(0.75f, offsetBarFraction(150), 1e-5f)
        assertEquals(0.25f, offsetBarFraction(-150), 1e-5f)
    }

    @Test
    fun hi_speed_fraction_maps_range_and_locks_in_dual_mode() {
        assertEquals(0.0f, hiSpeedFraction(1.0f, dualPlay = false), 1e-5f)
        assertEquals(0.5f, hiSpeedFraction(2.0f, dualPlay = false), 1e-5f)
        assertEquals(1.0f, hiSpeedFraction(3.0f, dualPlay = false), 1e-5f)
        assertEquals(0.0f, hiSpeedFraction(2.8f, dualPlay = true), 1e-5f)
        assertEquals(0.0f, hiSpeedFraction(0.5f, dualPlay = false), 1e-5f)
        assertEquals(1.0f, hiSpeedFraction(4.5f, dualPlay = false), 1e-5f)
    }

    @Test
    fun judge_area_preview_scale_converts_percent_and_clamps() {
        assertEquals(0.5f, judgeAreaPreviewScale(50), 1e-5f)
        assertEquals(1.0f, judgeAreaPreviewScale(100), 1e-5f)
        assertEquals(1.5f, judgeAreaPreviewScale(150), 1e-5f)
        assertEquals(0.5f, judgeAreaPreviewScale(10), 1e-5f)
        assertEquals(1.5f, judgeAreaPreviewScale(300), 1e-5f)
    }

    @Test
    fun preview_caption_y_fraction_maps_and_clamps() {
        assertEquals(0.2f, previewCaptionYFraction(20), 1e-5f)
        assertEquals(0.5f, previewCaptionYFraction(50), 1e-5f)
        assertEquals(0.8f, previewCaptionYFraction(80), 1e-5f)
        assertEquals(0.2f, previewCaptionYFraction(0), 1e-5f)
        assertEquals(0.8f, previewCaptionYFraction(100), 1e-5f)
    }

    @Test
    fun customize_tabs_cover_all_four_studio_pages() {
        assertEquals(4, CustomizeTab.entries.size)
    }

    @Test
    fun step_hi_speed_walks_every_tenth_cleanly_up_and_down_without_float_drift() {
        var speed = PlayerSettings.HI_SPEED_MIN
        for (i in 1..20) {
            speed = stepHiSpeed(speed, PlayerSettings.HI_SPEED_FINE)
            assertEquals((10 + i) / 10f, speed, 1e-6f)
        }
        assertEquals(PlayerSettings.HI_SPEED_MAX, speed, 1e-6f)
        assertEquals(PlayerSettings.HI_SPEED_MAX, stepHiSpeed(speed, PlayerSettings.HI_SPEED_STEP), 1e-6f)

        for (i in 19 downTo 0) {
            speed = stepHiSpeed(speed, -PlayerSettings.HI_SPEED_FINE)
            assertEquals((10 + i) / 10f, speed, 1e-6f)
        }
        assertEquals(PlayerSettings.HI_SPEED_MIN, speed, 1e-6f)
        assertEquals(PlayerSettings.HI_SPEED_MIN, stepHiSpeed(speed, -PlayerSettings.HI_SPEED_STEP), 1e-6f)
    }

    @Test
    fun symmetric_safe_padding_uses_max_of_floor_top_and_bottom() {
        assertEquals(48f, computeSymmetricSafePaddingDp(0f, 0f), 1e-5f)
        assertEquals(48f, computeSymmetricSafePaddingDp(28f, 34f), 1e-5f)
        assertEquals(62f, computeSymmetricSafePaddingDp(62f, 24f), 1e-5f)
        assertEquals(58f, computeSymmetricSafePaddingDp(18f, 58f), 1e-5f)
        assertEquals(36f, computeSymmetricSafePaddingDp(36f, 12f, minReserveDp = 24f), 1e-5f)
    }

    @Test
    fun parse_bundled_atlas_resolves_preview_roles() {
        val cwd = File(System.getProperty("user.dir") ?: ".").absoluteFile
        val candidates = listOf(
            "../../assets/skin/atlas.json",
            "../assets/skin/atlas.json",
            "assets/skin/atlas.json",
        )
        val file = candidates.map { File(cwd, it) }.firstOrNull { it.isFile }
            ?: throw AssertionError("assets/skin/atlas.json not found from ${cwd.path}")
        val parsed = parsePlayfieldAtlasJson(file.readText())
        assertNotNull(parsed)
        parsed!!
        assertTrue(parsed.width > 0 && parsed.height > 0)
        val requiredRoles = listOf(
            "tap_local",
            "tap_opponent",
            "top_local",
            "douji_ring",
            "douji_ring_classic",
            "collection_ring",
            "judge_line_local",
            "judge_bg_local",
            "judge_line_opponent",
            "judge_bg_opponent",
            "sub_line",
            "line_top_parts",
            "line_top_red",
            "line_top_blue",
            "line_top_red_mark_you",
            "line_top_blue_mark_you",
            "line_top_eff",
            "top_assist_bg",
            "top_assist_line",
            "hit_sparks",
            "hit_column",
            "slide_burst_flash",
            "hold_loop_ring",
            "long_head_local",
            "long_body_local",
            "long_tail_local",
            "wide_small_local",
            "hud_digits",
        )
        for (role in requiredRoles) {
            val rect = parsed.resolveSprite(role)
            assertNotNull("missing preview role '$role'", rect)
            assertTrue("invalid rect for '$role': $rect", rect!!.w > 0 && rect.h > 0)
        }
    }

    @Test
    fun parse_third_party_atlas_resolves_arcade_fallback_names_and_scales_safely() {
        val json = """
            {
              "atlas": {"width": 2048, "height": 1024},
              "sprites": {
                "obj_normal_red": {"x": 100, "y": 200, "w": 72, "h": 72},
                "eff_douji_normal": {"x": 200, "y": 200, "w": 102, "h": 102},
                "line_normal_red": {"x": 0, "y": 900, "w": 798, "h": 12}
              }
            }
        """.trimIndent()
        val parsed = requireNotNull(parsePlayfieldAtlasJson(json))
        assertEquals(SpriteRect(100, 200, 72, 72), parsed.resolveSprite("tap_local"))
        assertEquals(SpriteRect(200, 200, 102, 102), parsed.resolveSprite("douji_ring"))
        assertEquals(SpriteRect(0, 900, 798, 12), parsed.resolveSprite("judge_line_local"))

        // Downsampled 2x bitmap maps cleanly and clamps odd edges inside bounds.
        val (offset, size) = scaleSpriteRect(SpriteRect(100, 200, 72, 72), 2048, 1024, 1024, 512)
        assertEquals(IntOffset(50, 100), offset)
        assertEquals(IntSize(36, 36), size)

        val (clampedOff, clampedSize) = scaleSpriteRect(SpriteRect(2040, 1020, 40, 40), 2048, 1024, 1024, 512)
        assertTrue(clampedOff.x + clampedSize.width <= 1024)
        assertTrue(clampedOff.y + clampedSize.height <= 512)
    }

    @Test
    fun resolve_bundled_sprite_prefers_primary_and_falls_back_per_role() {
        val primary = ParsedAtlas(
            width = 256,
            height = 256,
            sprites = mapOf("obj_normal_red" to SpriteRect(10, 20, 64, 64)),
            roles = emptyMap(),
        )
        val fallback = ParsedAtlas(
            width = 512,
            height = 512,
            sprites = mapOf(
                "obj_normal_red" to SpriteRect(0, 0, 72, 72),
                "hit_sparks" to SpriteRect(100, 100, 48, 48),
            ),
            roles = emptyMap(),
        )

        val tap = requireNotNull(resolveBundledSprite(primary, fallback, "tap_local"))
        assertEquals(true to SpriteRect(10, 20, 64, 64), tap)

        val sparks = requireNotNull(resolveBundledSprite(primary, fallback, "hit_sparks"))
        assertEquals(false to SpriteRect(100, 100, 48, 48), sparks)
    }

    @Test
    fun valid_atlas_manifest_rejects_zero_dimensions_and_out_of_bounds_sprites() {
        val ok = ParsedAtlas(128, 128, mapOf("a" to SpriteRect(0, 0, 128, 128)), emptyMap())
        val zeroAtlas = ParsedAtlas(0, 128, emptyMap(), emptyMap())
        val oob = ParsedAtlas(128, 128, mapOf("a" to SpriteRect(100, 0, 40, 32)), emptyMap())
        val zeroSprite = ParsedAtlas(128, 128, mapOf("a" to SpriteRect(0, 0, 0, 32)), emptyMap())
        val negSprite = ParsedAtlas(128, 128, mapOf("a" to SpriteRect(-1, 0, 10, 10)), emptyMap())

        assertTrue(isValidAtlasManifest(ok))
        assertTrue(!isValidAtlasManifest(zeroAtlas))
        assertTrue(!isValidAtlasManifest(oob))
        assertTrue(!isValidAtlasManifest(zeroSprite))
        assertTrue(!isValidAtlasManifest(negSprite))
    }
}
