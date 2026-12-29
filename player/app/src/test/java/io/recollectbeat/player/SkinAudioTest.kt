package io.recollectbeat.player

import java.io.File
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

class SkinAudioTest {
    @get:Rule val folder = TemporaryFolder()

    private fun sample(name: String) = File(folder.root, name).apply {
        parentFile?.mkdirs()
        writeBytes(byteArrayOf(1))
    }

    @Test fun resolvesIndependentPacksAndSerializesTheSelectedMetadata() {
        val audio = JSONObject()
        val keys = listOf(
            "hit_just", "hit_great", "hit_good", "rival", "long_on", "long_loop", "long_end",
            "hit_correct", "bigbang", "bigbang_rival", "damage", "countdown", "fc", "exc",
        )
        val files = keys.associate { key ->
            audio.put(key, JSONObject().put("pack", key).put("src", "a.wav").put("gain", 0.25))
            "$key#a.wav" to sample("$key.wav")
        }
        audio.getJSONObject("countdown").put("align", "end_at_song_start").put("offset_ms", -45)
        val skin = SkinAudio(audio, files::get)
        val slots = skin.game(folder.root, "", true, emptyMap())
        val json = JSONObject(slots.nativeCandidates())
        assertEquals(keys.toSet(), slots.keys)
        for (key in keys) {
            val spec = json.getJSONArray(key).getJSONObject(0)
            assertEquals(files.getValue("$key#a.wav").absolutePath, spec.getString("path"))
            assertEquals(0.25, spec.getDouble("gain"), 0.0)
        }
        val cue = json.getJSONArray("countdown").getJSONObject(0)
        assertEquals("end_at_song_start", cue.getString("align"))
        assertEquals(-45, cue.getInt("offset_ms"))
        val muted = skin.game(folder.root, "", false, emptyMap())
        assertEquals(setOf("countdown", "fc", "exc"), slots.keys - muted.keys)
    }

    @Test fun noFlatTapOrJustVariantIsEverBorrowedForTheLoop() {
        val skin = SkinAudio(null) { null }
        for (family in listOf("flat", "directory")) {
            val file = sample(if (family == "flat") "hit/flat.wav" else "hit/directory/just.wav")
            val slots = skin.game(folder.root, family, true, emptyMap())
            assertEquals(setOf("hit_just", "hit_great", "hit_good"), slots.keys)
            assertTrue(slots.values.all { it.single().file == file })
        }
        val loop = sample("hit/default1/long_loop.wav")
        assertEquals(loop, skin.game(folder.root, "flat", true, emptyMap()).getValue("long_loop").single().file)
    }

    @Test fun missingAssetsFallBackPerSlotAndUiMuteIsPreserved() {
        val audio = JSONObject("""{
            "hit_good":{"pack":"missing","src":"tap.wav"},
            "hit_correct":{"pack":"fx","src":"tap.wav","gain":0},
            "ui_click":{"pack":"fx","src":"tap.wav","gain":0},
            "decide":{"pack":"fx","src":"tap.wav","gain":0.5},
            "result_in":{"pack":"fx","src":"tap.wav"}
        }""")
        val fx = sample("fx.wav")
        val builtin = sample("default.wav")
        val skin = SkinAudio(audio) { fx.takeIf { _ -> it == "fx#tap.wav" } }
        val slots = skin.game(folder.root, "", true, REQUIRED_HIT_SFX.associateWith { builtin })
        assertEquals(builtin, slots.getValue("hit_good").single().file)
        assertEquals(listOf(0f, 1f), slots.getValue("hit_correct").map { it.gain })
        assertEquals(0f, skin.ui("select")?.gain)
        assertEquals(0.5f, skin.ui("decide")?.gain)
        assertEquals(fx, skin.ui("result_in")?.file)
        assertFalse(slots.containsKey("decide"))
    }
}
