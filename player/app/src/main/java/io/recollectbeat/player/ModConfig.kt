package io.recollectbeat.player

import androidx.annotation.StringRes
import org.json.JSONArray
import org.json.JSONObject
import java.util.Locale
import kotlin.math.roundToInt

/** Display grouping for the 19 play mods, matching the READY mod cards. */
enum class ModCategory(@get:StringRes val labelRes: Int) {
    DifficultyReduction(R.string.mod_cat_reduction),
    DifficultyIncrease(R.string.mod_cat_increase),
    Automation(R.string.mod_cat_automation),
    Custom(R.string.mod_cat_conversion),
    Fun(R.string.mod_cat_fun),
}

/** One of the 19 play mods in `rbsim::MOD_ORDER`. [code] is the two-letter monogram. */
enum class ModId(
    val wireId: String,
    val code: String,
    val category: ModCategory,
    @get:StringRes val nameRes: Int,
    @get:StringRes val descRes: Int,
    val isRate: Boolean = false,
) {
    EASY("easy", "EZ", ModCategory.DifficultyReduction, R.string.mod_easy, R.string.mod_easy_desc),
    HALF_TIME("half_time", "HT", ModCategory.DifficultyReduction, R.string.mod_half_time, R.string.mod_half_time_desc, isRate = true),
    STRAIGHT_FALL("straight_fall", "SF", ModCategory.DifficultyReduction, R.string.mod_straight_fall, R.string.mod_straight_fall_desc),
    DOUBLE_TIME("double_time", "DT", ModCategory.DifficultyIncrease, R.string.mod_double_time, R.string.mod_double_time_desc, isRate = true),
    NIGHTCORE("nightcore", "NC", ModCategory.DifficultyIncrease, R.string.mod_nightcore, R.string.mod_nightcore_desc, isRate = true),
    HARD_ROCK("hard_rock", "HR", ModCategory.DifficultyIncrease, R.string.mod_hard_rock, R.string.mod_hard_rock_desc),
    SUDDEN_DEATH("sudden_death", "SD", ModCategory.DifficultyIncrease, R.string.mod_sudden_death, R.string.mod_sudden_death_desc),
    PERFECT("perfect", "PF", ModCategory.DifficultyIncrease, R.string.mod_perfect, R.string.mod_perfect_desc),
    HIDDEN("hidden", "HD", ModCategory.DifficultyIncrease, R.string.mod_hidden, R.string.mod_hidden_desc),
    INVISIBLE("invisible", "IN", ModCategory.DifficultyIncrease, R.string.mod_invisible, R.string.mod_invisible_desc),
    FLASHLIGHT("flashlight", "FL", ModCategory.DifficultyIncrease, R.string.mod_flashlight, R.string.mod_flashlight_desc),
    AUTOPLAY("autoplay", "AT", ModCategory.Automation, R.string.mod_autoplay, R.string.mod_autoplay_desc),
    RELAX("relax", "RX", ModCategory.Automation, R.string.mod_relax, R.string.mod_relax_desc),
    CUSTOM_SPEED("custom_speed", "CS", ModCategory.Custom, R.string.mod_custom_speed, R.string.mod_custom_speed_desc, isRate = true),
    INFINITE_JUST_REFLEC("infinite_just_reflec", "IJ", ModCategory.Custom, R.string.mod_infinite_just_reflec, R.string.mod_infinite_just_reflec_desc),
    MUTED("muted", "MU", ModCategory.Fun, R.string.mod_muted, R.string.mod_muted_desc),
    SYNESTHESIA("synesthesia", "SY", ModCategory.Fun, R.string.mod_synesthesia, R.string.mod_synesthesia_desc),
    WIND_UP("wind_up", "WU", ModCategory.Fun, R.string.mod_wind_up, R.string.mod_wind_up_desc, isRate = true),
    WIND_DOWN("wind_down", "WD", ModCategory.Fun, R.string.mod_wind_down, R.string.mod_wind_down_desc, isRate = true),
    ;

    /** Every mod that cannot be enabled together with this one (`rbsim::Mods::validate`). */
    fun conflictsWith(): Set<ModId> {
        val conflicts = linkedSetOf<ModId>()
        when (this) {
            EASY -> conflicts += HARD_ROCK
            HARD_ROCK -> conflicts += EASY
            SUDDEN_DEATH -> conflicts += PERFECT
            PERFECT -> conflicts += SUDDEN_DEATH
            AUTOPLAY -> conflicts += RELAX
            RELAX -> conflicts += AUTOPLAY
            INVISIBLE -> {
                conflicts += HIDDEN
                conflicts += FLASHLIGHT
            }
            HIDDEN -> conflicts += INVISIBLE
            FLASHLIGHT -> conflicts += INVISIBLE
            else -> Unit
        }
        if (isRate) {
            entries.forEach { other -> if (other != this && other.isRate) conflicts += other }
        }
        return conflicts
    }

    companion object {
        fun fromWireId(id: String): ModId? = entries.firstOrNull { it.wireId == id }
    }
}

/** Pure-Kotlin play mod selection and per-rate parameters. Serializes to `rbsim::ModsSnapshot`. */
data class ModConfig(
    val enabled: Set<ModId> = emptySet(),
    val halfTimeRate: Float = DEFAULT_HALF_TIME,
    val doubleTimeRate: Float = DEFAULT_DOUBLE_TIME,
    val nightcoreRate: Float = DEFAULT_NIGHTCORE,
    val customSpeedRate: Float = DEFAULT_CUSTOM_SPEED,
    val windUpInitial: Float = DEFAULT_WIND_UP_INITIAL,
    val windUpFinal: Float = DEFAULT_WIND_UP_FINAL,
    val windDownInitial: Float = DEFAULT_WIND_DOWN_INITIAL,
    val windDownFinal: Float = DEFAULT_WIND_DOWN_FINAL,
) {
    val anyEnabled: Boolean get() = enabled.isNotEmpty()
    /** Only Autoplay is unranked; every other mod still records its run. */
    val isUnranked: Boolean get() = autoplay
    val activeRateMod: ModId? get() = enabled.firstOrNull { it.isRate }
    val autoplay: Boolean get() = ModId.AUTOPLAY in enabled

    val halfTimeMin: Float get() = HALF_TIME_MIN
    val halfTimeMax: Float get() = HALF_TIME_MAX
    val doubleTimeMin: Float get() = SPEED_MIN
    val doubleTimeMax: Float get() = SPEED_MAX
    val nightcoreMin: Float get() = SPEED_MIN
    val nightcoreMax: Float get() = SPEED_MAX
    val customSpeedMin: Float get() = RATE_MIN
    val customSpeedMax: Float get() = RATE_MAX

    fun isPitchPreserved(rateMod: ModId): Boolean = when (rateMod) {
        ModId.HALF_TIME, ModId.DOUBLE_TIME, ModId.CUSTOM_SPEED -> true
        ModId.NIGHTCORE, ModId.WIND_UP, ModId.WIND_DOWN -> false
        else -> false
    }

    /** Enabled mods in canonical enum order, matching `rbsim::Mods::enabled_ids`. */
    fun orderedEnabled(): List<ModId> = ModId.entries.filter { it in enabled }

    /** Active mods that conflict with [mod]. */
    fun conflictsFor(mod: ModId): Set<ModId> {
        val conflicts = mod.conflictsWith()
        return enabled.filterTo(linkedSetOf()) { it != mod && it in conflicts }
    }

    /**
     * Enables or disables [mod], auto-disabling conflicting active mods. Returns the next config
     * and the conflicting mods that were removed (empty when disabling or no conflict was active).
     */
    fun toggle(mod: ModId): Pair<ModConfig, Set<ModId>> {
        if (mod in enabled) {
            return copy(enabled = enabled - mod) to emptySet()
        }
        val removed = conflictsFor(mod)
        return copy(enabled = (enabled - removed) + mod) to removed
    }

    fun withAutoplay(on: Boolean): ModConfig =
        if (on) {
            copy(enabled = (enabled - ModId.RELAX) + ModId.AUTOPLAY)
        } else {
            copy(enabled = enabled - ModId.AUTOPLAY)
        }

    fun clearAll(): ModConfig = copy(enabled = emptySet())

    fun resetRateDefaults(mod: ModId): ModConfig = when (mod) {
        ModId.HALF_TIME -> copy(halfTimeRate = DEFAULT_HALF_TIME)
        ModId.DOUBLE_TIME -> copy(doubleTimeRate = DEFAULT_DOUBLE_TIME)
        ModId.NIGHTCORE -> copy(nightcoreRate = DEFAULT_NIGHTCORE)
        ModId.CUSTOM_SPEED -> copy(customSpeedRate = DEFAULT_CUSTOM_SPEED)
        ModId.WIND_UP -> copy(windUpInitial = DEFAULT_WIND_UP_INITIAL, windUpFinal = DEFAULT_WIND_UP_FINAL)
        ModId.WIND_DOWN -> copy(windDownInitial = DEFAULT_WIND_DOWN_INITIAL, windDownFinal = DEFAULT_WIND_DOWN_FINAL)
        else -> this
    }

    fun withHalfTimeRate(value: Float): ModConfig =
        copy(halfTimeRate = clampRate(value, DEFAULT_HALF_TIME, HALF_TIME_MIN, HALF_TIME_MAX))

    fun withDoubleTimeRate(value: Float): ModConfig =
        copy(doubleTimeRate = clampRate(value, DEFAULT_DOUBLE_TIME, SPEED_MIN, SPEED_MAX))

    fun withNightcoreRate(value: Float): ModConfig =
        copy(nightcoreRate = clampRate(value, DEFAULT_NIGHTCORE, SPEED_MIN, SPEED_MAX))

    fun withCustomSpeedRate(value: Float): ModConfig =
        copy(customSpeedRate = clampRate(value, DEFAULT_CUSTOM_SPEED, RATE_MIN, RATE_MAX))

    /**
     * Combined normalization matching JS `setModRate` with both endpoints supplied:
     * `wind_up` keeps the requested initial and raises final when they cross; `wind_down`
     * keeps the requested initial and lowers final when they cross.
     */
    fun withWindUp(initial: Float, final: Float): ModConfig {
        var safeInitial = clampRate(initial, DEFAULT_WIND_UP_INITIAL, RAMP_MIN, RAMP_MAX)
        var safeFinal = clampRate(final, DEFAULT_WIND_UP_FINAL, RAMP_MIN + 0.01f, RAMP_MAX)
        if (safeInitial >= safeFinal) {
            safeFinal = clampRate(round2Float(safeInitial + 0.01f), DEFAULT_WIND_UP_FINAL, RAMP_MIN + 0.01f, RAMP_MAX)
            if (safeInitial >= safeFinal) {
                safeInitial = clampRate(round2Float(safeFinal - 0.01f), DEFAULT_WIND_UP_INITIAL, RAMP_MIN, RAMP_MAX)
            }
        }
        return copy(windUpInitial = safeInitial, windUpFinal = safeFinal)
    }

    fun withWindUpInitial(value: Float): ModConfig {
        val maxInitial = (windUpFinal - 0.01f).coerceAtLeast(RAMP_MIN)
        return copy(windUpInitial = clampRate(value, DEFAULT_WIND_UP_INITIAL, RAMP_MIN, maxInitial))
    }

    fun withWindUpFinal(value: Float): ModConfig {
        val minFinal = (windUpInitial + 0.01f).coerceAtMost(RAMP_MAX)
        return copy(windUpFinal = clampRate(value, DEFAULT_WIND_UP_FINAL, minFinal, RAMP_MAX))
    }

    fun withWindDown(initial: Float, final: Float): ModConfig {
        var safeInitial = clampRate(initial, DEFAULT_WIND_DOWN_INITIAL, RAMP_MIN + 0.01f, RAMP_MAX)
        var safeFinal = clampRate(final, DEFAULT_WIND_DOWN_FINAL, RAMP_MIN, RAMP_MAX)
        if (safeInitial <= safeFinal) {
            safeFinal = clampRate(round2Float(safeInitial - 0.01f), DEFAULT_WIND_DOWN_FINAL, RAMP_MIN, RAMP_MAX)
            if (safeInitial <= safeFinal) {
                safeInitial = clampRate(round2Float(safeFinal + 0.01f), DEFAULT_WIND_DOWN_INITIAL, RAMP_MIN + 0.01f, RAMP_MAX)
            }
        }
        return copy(windDownInitial = safeInitial, windDownFinal = safeFinal)
    }

    fun withWindDownInitial(value: Float): ModConfig {
        val minInitial = (windDownFinal + 0.01f).coerceAtMost(RAMP_MAX)
        return copy(windDownInitial = clampRate(value, DEFAULT_WIND_DOWN_INITIAL, minInitial, RAMP_MAX))
    }

    fun withWindDownFinal(value: Float): ModConfig {
        val maxFinal = (windDownInitial - 0.01f).coerceAtLeast(RAMP_MIN)
        return copy(windDownFinal = clampRate(value, DEFAULT_WIND_DOWN_FINAL, RAMP_MIN, maxFinal))
    }

    fun rateSummary(mod: ModId? = activeRateMod): String? = when (mod) {
        ModId.HALF_TIME -> "${formatTwo(halfTimeRate)}×"
        ModId.DOUBLE_TIME -> "${formatTwo(doubleTimeRate)}×"
        ModId.NIGHTCORE -> "${formatTwo(nightcoreRate)}×"
        ModId.CUSTOM_SPEED -> "${formatTwo(customSpeedRate)}×"
        ModId.WIND_UP -> "${formatTwo(windUpInitial)}→${formatTwo(windUpFinal)}×"
        ModId.WIND_DOWN -> "${formatTwo(windDownInitial)}→${formatTwo(windDownFinal)}×"
        else -> null
    }

    /** Compact rate readout for small badges/tiles: constant rates keep two decimals, ramps trim zeros. */
    fun compactRateSummary(mod: ModId? = activeRateMod): String? = when (mod) {
        ModId.HALF_TIME -> "${formatTwo(halfTimeRate)}×"
        ModId.DOUBLE_TIME -> "${formatTwo(doubleTimeRate)}×"
        ModId.NIGHTCORE -> "${formatTwo(nightcoreRate)}×"
        ModId.CUSTOM_SPEED -> "${formatTwo(customSpeedRate)}×"
        ModId.WIND_UP -> "${compactDecimal(windUpInitial)}→${compactDecimal(windUpFinal)}×"
        ModId.WIND_DOWN -> "${compactDecimal(windDownInitial)}→${compactDecimal(windDownFinal)}×"
        else -> null
    }

    /** Pill label: monogram plus the rate summary when an active rate mod is shown. */
    fun badgeLabel(mod: ModId): String {
        if (!mod.isRate || mod !in enabled) return mod.code
        val summary = compactRateSummary(mod) ?: return mod.code
        return "${mod.code} $summary"
    }

    /** Product of the non-rate mod multipliers, floored at 0.01 (matches `rbsim::mods`). */
    fun staticScoreMultiplier(): Double {
        var multiplier = 1.0
        for ((mod, factor) in STATIC_MULTIPLIERS) {
            if (mod in enabled) multiplier *= factor
        }
        return multiplier.coerceAtLeast(MULTIPLIER_FLOOR)
    }

    /** Score multiplier at one instantaneous playback rate (static mods times the rate curve). */
    fun scoreMultiplierAtRate(rate: Double): Double =
        (staticScoreMultiplier() * rateMultiplier(rate)).coerceAtLeast(MULTIPLIER_FLOOR)

    /** Configured multiplier; ramps use the midpoint of their start and end multipliers. */
    fun scoreMultiplier(): Double = when (val rateMod = activeRateMod) {
        null -> staticScoreMultiplier()
        ModId.WIND_UP, ModId.WIND_DOWN -> {
            val (start, end) = scoreMultiplierRange()
            ((start + end) * 0.5).coerceAtLeast(MULTIPLIER_FLOOR)
        }
        ModId.HALF_TIME -> scoreMultiplierAtRate(canonicalRate(halfTimeRate))
        ModId.DOUBLE_TIME -> scoreMultiplierAtRate(canonicalRate(doubleTimeRate))
        ModId.NIGHTCORE -> scoreMultiplierAtRate(canonicalRate(nightcoreRate))
        ModId.CUSTOM_SPEED -> scoreMultiplierAtRate(canonicalRate(customSpeedRate))
        else -> staticScoreMultiplier()
    }

    /** Start and end score multipliers; constant-rate and unmodded configs return `(m, m)`. */
    fun scoreMultiplierRange(): Pair<Double, Double> = when (activeRateMod) {
        ModId.WIND_UP -> scoreMultiplierAtRate(canonicalRate(windUpInitial)) to
            scoreMultiplierAtRate(canonicalRate(windUpFinal))
        ModId.WIND_DOWN -> scoreMultiplierAtRate(canonicalRate(windDownInitial)) to
            scoreMultiplierAtRate(canonicalRate(windDownFinal))
        else -> {
            val multiplier = scoreMultiplier()
            multiplier to multiplier
        }
    }

    /** Multiplier label for [mod] alone, using this config's rate parameters. */
    fun singleModMultiplierLabel(mod: ModId): String =
        copy(enabled = setOf(mod)).scoreMultiplierLabel()

    /** `×1.23` for constant or no rate; `×1.00→1.23` for ramps. */
    fun scoreMultiplierLabel(): String =
        modMultiplierLabel(scoreMultiplier(), scoreMultiplierRange())

    /** Whether UI pills should show a score multiplier (non-Autoplay and not 1.00×). */
    fun showsScoreMultiplier(): Boolean {
        if (autoplay || enabled.isEmpty()) return false
        val multiplier = scoreMultiplier()
        val (start, end) = scoreMultiplierRange()
        return kotlin.math.abs(multiplier - 1.0) > 1e-6 ||
            kotlin.math.abs(start - 1.0) > 1e-6 ||
            kotlin.math.abs(end - 1.0) > 1e-6
    }

    /** Serializes the `rbsim::ModsSnapshot` expected by `nativeLoadSong`; empty when no mod is on. */
    fun toNativeJson(): String {
        if (!anyEnabled) return ""
        val root = JSONObject()
        val array = JSONArray()
        orderedEnabled().forEach { array.put(it.wireId) }
        root.put("enabled", array)
        val rateMod = activeRateMod
        if (rateMod != null) {
            val rate = when (rateMod) {
                ModId.HALF_TIME -> halfTimeRate
                ModId.DOUBLE_TIME -> doubleTimeRate
                ModId.NIGHTCORE -> nightcoreRate
                ModId.CUSTOM_SPEED -> customSpeedRate
                ModId.WIND_UP, ModId.WIND_DOWN -> if (rateMod == ModId.WIND_UP) windUpFinal else windDownFinal
                else -> 1f
            }
            val initial = when (rateMod) {
                ModId.HALF_TIME -> halfTimeRate
                ModId.DOUBLE_TIME -> doubleTimeRate
                ModId.NIGHTCORE -> nightcoreRate
                ModId.CUSTOM_SPEED -> customSpeedRate
                ModId.WIND_UP -> windUpInitial
                ModId.WIND_DOWN -> windDownInitial
                else -> rate
            }
            val finalRate = when (rateMod) {
                ModId.HALF_TIME -> halfTimeRate
                ModId.DOUBLE_TIME -> doubleTimeRate
                ModId.NIGHTCORE -> nightcoreRate
                ModId.CUSTOM_SPEED -> customSpeedRate
                ModId.WIND_UP -> windUpFinal
                ModId.WIND_DOWN -> windDownFinal
                else -> rate
            }
            val rateObject = JSONObject()
            rateObject.put("kind", rateMod.wireId)
            rateObject.put("rate", jsonNumber(rate))
            rateObject.put("initial", jsonNumber(initial))
            rateObject.put("final_rate", jsonNumber(finalRate))
            rateObject.put("pitch", if (isPitchPreserved(rateMod)) "preserve" else "follow_rate")
            root.put("rate", rateObject)
        }
        return root.toString()
    }

    /** Storage form: native snapshot fields plus remembered parameters for every rate mod. */
    fun toStorageJson(): String {
        val root = if (anyEnabled) JSONObject(toNativeJson()) else JSONObject().apply {
            put("enabled", JSONArray())
        }
        root.put("schema", STORAGE_SCHEMA)
        val rates = JSONObject()
        rates.put("half_time", jsonNumber(halfTimeRate))
        rates.put("double_time", jsonNumber(doubleTimeRate))
        rates.put("nightcore", jsonNumber(nightcoreRate))
        rates.put("custom_speed", jsonNumber(customSpeedRate))
        rates.put("wind_up_initial", jsonNumber(windUpInitial))
        rates.put("wind_up_final", jsonNumber(windUpFinal))
        rates.put("wind_down_initial", jsonNumber(windDownInitial))
        rates.put("wind_down_final", jsonNumber(windDownFinal))
        root.put("rates", rates)
        return root.toString()
    }

    companion object {
        const val RATE_MIN = 0.50f
        const val RATE_MAX = 2.00f
        const val RAMP_MIN = 0.50f
        const val RAMP_MAX = 2.00f
        const val HALF_TIME_MIN = 0.50f
        const val HALF_TIME_MAX = 0.99f
        const val SPEED_MIN = 1.01f
        const val SPEED_MAX = 2.00f
        const val DEFAULT_HALF_TIME = 0.75f
        const val DEFAULT_DOUBLE_TIME = 1.50f
        const val DEFAULT_NIGHTCORE = 1.50f
        const val DEFAULT_CUSTOM_SPEED = 1.00f
        const val DEFAULT_WIND_UP_INITIAL = 1.00f
        const val DEFAULT_WIND_UP_FINAL = 1.50f
        const val DEFAULT_WIND_DOWN_INITIAL = 1.00f
        const val DEFAULT_WIND_DOWN_FINAL = 0.75f

        const val STORAGE_SCHEMA = 2

        private const val MULTIPLIER_FLOOR = 0.01

        private val STATIC_MULTIPLIERS = listOf(
            ModId.EASY to 0.80,
            ModId.STRAIGHT_FALL to 0.85,
            ModId.HARD_ROCK to 1.09,
            ModId.SUDDEN_DEATH to 1.00,
            ModId.PERFECT to 1.00,
            ModId.HIDDEN to 1.04,
            ModId.INVISIBLE to 1.25,
            ModId.FLASHLIGHT to 1.20,
            ModId.AUTOPLAY to 1.00,
            ModId.RELAX to 0.10,
            ModId.INFINITE_JUST_REFLEC to 0.85,
            ModId.MUTED to 1.00,
            ModId.SYNESTHESIA to 0.80,
        )

        /** Per-note score factor for a playback rate, matching `rbsim::mods::rate_multiplier`. */
        fun rateMultiplier(rate: Double): Double {
            if (!rate.isFinite()) return 1.0
            val clamped = rate.coerceIn(0.50, 2.00)
            return when {
                clamped <= 0.75 -> 0.20 + (clamped - 0.50) / 0.25 * (0.55 - 0.20)
                clamped < 1.00 -> 0.55 + (clamped - 0.75) / 0.25 * (1.00 - 0.55)
                clamped == 1.00 -> 1.00
                else -> 1.00 + (clamped - 1.00) * 0.46
            }
        }

        /**
         * Parses either [toStorageJson] or `rbsim::ModsSnapshot`. Legacy standalone switches
         * (`autoplay`, `vertical_fall`, `infinite_just_reflec`) are migrated only when no mods
         * JSON exists or when reading a pre-schema-2 storage blob; schema-2 storage trusts
         * `mods` alone so a switch turned off stays off. Conflicts are resolved in canonical
         * enum order and all rates are clamped to `rbsim::mods` bounds.
         */
        fun fromJson(
            json: String?,
            legacyAutoplay: Boolean = false,
            legacyVerticalFall: Boolean = false,
            legacyInfiniteJustReflec: Boolean = false,
        ): ModConfig {
            if (json.isNullOrBlank()) {
                val enabled = linkedSetOf<ModId>()
                if (legacyAutoplay) enabled += ModId.AUTOPLAY
                if (legacyVerticalFall) enabled += ModId.STRAIGHT_FALL
                if (legacyInfiniteJustReflec) enabled += ModId.INFINITE_JUST_REFLEC
                return ModConfig(enabled = enabled)
            }
            val root = runCatching { JSONObject(json.trim()) }.getOrNull() ?: return ModConfig()
            var config = ModConfig()

            root.optJSONObject("rates")?.let { rates ->
                if (rates.has("half_time")) {
                    config = config.withHalfTimeRate(rates.optDouble("half_time", DEFAULT_HALF_TIME.toDouble()).toFloat())
                }
                if (rates.has("double_time")) {
                    config = config.withDoubleTimeRate(rates.optDouble("double_time", DEFAULT_DOUBLE_TIME.toDouble()).toFloat())
                }
                if (rates.has("nightcore")) {
                    config = config.withNightcoreRate(rates.optDouble("nightcore", DEFAULT_NIGHTCORE.toDouble()).toFloat())
                }
                if (rates.has("custom_speed")) {
                    config = config.withCustomSpeedRate(rates.optDouble("custom_speed", DEFAULT_CUSTOM_SPEED.toDouble()).toFloat())
                }
                if (rates.has("wind_up_initial") || rates.has("wind_up_final")) {
                    val initial = rates.optDouble("wind_up_initial", config.windUpInitial.toDouble()).toFloat()
                    val final = rates.optDouble("wind_up_final", config.windUpFinal.toDouble()).toFloat()
                    config = config.withWindUp(initial, final)
                }
                if (rates.has("wind_down_initial") || rates.has("wind_down_final")) {
                    val initial = rates.optDouble("wind_down_initial", config.windDownInitial.toDouble()).toFloat()
                    val final = rates.optDouble("wind_down_final", config.windDownFinal.toDouble()).toFloat()
                    config = config.withWindDown(initial, final)
                }
            }

            val requested = linkedSetOf<ModId>()
            root.optJSONArray("enabled")?.let { array ->
                for (index in 0 until array.length()) {
                    val wireId = array.optString(index, "")
                    if (wireId.isNotBlank()) ModId.fromWireId(wireId)?.let { requested += it }
                }
            }

            // Pre-schema-2 storage never wrote STRAIGHT_FALL / INFINITE_JUST_REFLEC into
            // `enabled`; absorb the old standalone switches once, during that migration.
            val legacyStorage = root.has("rates") && root.optInt("schema", 0) < STORAGE_SCHEMA
            if (legacyStorage) {
                if (legacyAutoplay) requested += ModId.AUTOPLAY
                if (legacyVerticalFall) requested += ModId.STRAIGHT_FALL
                if (legacyInfiniteJustReflec) requested += ModId.INFINITE_JUST_REFLEC
            }

            val rateObject = root.optJSONObject("rate")
            val rateKind = rateObject
                ?.optString("kind", "")
                ?.takeIf { it.isNotBlank() }
                ?.let(ModId::fromWireId)
                ?.takeIf { it.isRate }
            if (rateObject != null && rateKind != null) {
                config = applySnapshotRate(config, rateKind, rateObject)
                requested += rateKind
            }

            val accepted = linkedSetOf<ModId>()
            for (mod in ModId.entries) {
                if (mod !in requested) continue
                if (accepted.any { it in mod.conflictsWith() }) continue
                accepted += mod
            }
            return config.copy(enabled = accepted)
        }

        private fun applySnapshotRate(config: ModConfig, kind: ModId, rate: JSONObject): ModConfig {
            fun numberOrNull(key: String): Float? =
                if (rate.has(key) && !rate.isNull(key)) rate.optDouble(key, Double.NaN).toFloat() else null

            val rateValue = numberOrNull("rate")
            val initialValue = numberOrNull("initial")
            val finalValue = numberOrNull("final_rate")
            return when (kind) {
                ModId.HALF_TIME -> config.withHalfTimeRate(rateValue ?: DEFAULT_HALF_TIME)
                ModId.DOUBLE_TIME -> config.withDoubleTimeRate(rateValue ?: DEFAULT_DOUBLE_TIME)
                ModId.NIGHTCORE -> config.withNightcoreRate(rateValue ?: DEFAULT_NIGHTCORE)
                ModId.CUSTOM_SPEED -> config.withCustomSpeedRate(rateValue ?: DEFAULT_CUSTOM_SPEED)
                ModId.WIND_UP -> config.withWindUp(
                    initialValue ?: rateValue ?: DEFAULT_WIND_UP_INITIAL,
                    finalValue ?: rateValue ?: DEFAULT_WIND_UP_FINAL,
                )
                ModId.WIND_DOWN -> config.withWindDown(
                    initialValue ?: rateValue ?: DEFAULT_WIND_DOWN_INITIAL,
                    finalValue ?: rateValue ?: DEFAULT_WIND_DOWN_FINAL,
                )
                else -> config
            }
        }

        private fun clampRate(value: Float, fallback: Float, min: Float, max: Float): Float {
            val rounded = if (value.isFinite()) (value * 100f).roundToInt() / 100f else fallback
            return rounded.coerceIn(min, max)
        }

        private fun formatTwo(value: Float): String = String.format(Locale.ROOT, "%.2f", value)

        private fun compactDecimal(value: Float): String {
            val text = formatTwo(value)
            return if (text.endsWith("0")) text.dropLast(1) else text
        }

        private fun jsonNumber(value: Float): Double = formatTwo(value).toDouble()
    }
}

private fun canonicalRate(value: Float): Double =
    (value.toDouble() * 100.0).roundToInt() / 100.0

private fun round2Float(value: Float): Float =
    ((value.toDouble() * 100.0).roundToInt() / 100.0).toFloat()

internal fun formatMultiplierValue(value: Double): String =
    String.format(Locale.ROOT, "%.2f", value.takeIf { it.isFinite() } ?: 1.0)

/** Formats a constant multiplier as `×1.23`, or a ramp range as `×1.00→1.23`. */
internal fun modMultiplierLabel(multiplier: Double, range: Pair<Double, Double>): String {
    val safeMultiplier = multiplier.takeIf { it.isFinite() } ?: 1.0
    val start = range.first.takeIf { it.isFinite() } ?: safeMultiplier
    val end = range.second.takeIf { it.isFinite() } ?: safeMultiplier
    return if (start == end) {
        "×${formatMultiplierValue(safeMultiplier)}"
    } else {
        "×${formatMultiplierValue(start)}→${formatMultiplierValue(end)}"
    }
}

internal fun modMultiplierValueLabel(multiplier: Double): String =
    "×${formatMultiplierValue(multiplier)}"
