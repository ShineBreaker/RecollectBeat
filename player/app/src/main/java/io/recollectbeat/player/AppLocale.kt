package io.recollectbeat.player

import android.content.Context
import android.content.res.Configuration
import androidx.activity.compose.LocalActivityResultRegistryOwner
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.remember
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import java.util.Locale

/** App language preference persisted as [savedValue] (`system|zh-CN|en|ja`). */
enum class AppLanguage(val savedValue: String) {
    System("system"),
    ZhCn("zh-CN"),
    En("en"),
    Ja("ja");

    companion object {
        fun fromSaved(value: String?): AppLanguage =
            entries.firstOrNull { it.savedValue == value } ?: System
    }
}

const val DEFAULT_LANGUAGE_TAG = "zh-CN"
val SUPPORTED_LANGUAGE_TAGS = setOf("zh-CN", "en", "ja")

/** Maps a system language tag to a supported locale by its language subtag; unknown falls back to zh-CN. */
fun mapSystemLanguageTag(tag: String?): String {
    val language = tag?.replace('_', '-')?.substringBefore('-')?.lowercase()
    return when (language) {
        "zh" -> "zh-CN"
        "en" -> "en"
        "ja" -> "ja"
        else -> DEFAULT_LANGUAGE_TAG
    }
}

/** Explicit preference wins; [AppLanguage.System] follows the system language tag. */
fun resolveLanguageTag(language: AppLanguage, systemTag: String?): String = when (language) {
    AppLanguage.System -> mapSystemLanguageTag(systemTag)
    AppLanguage.ZhCn -> "zh-CN"
    AppLanguage.En -> "en"
    AppLanguage.Ja -> "ja"
}

/** Asset suffix for localized skin variants: zh-CN uses the base Chinese name, en/ja add a suffix. */
fun localeAssetSuffix(localeTag: String): String =
    when (localeTag.replace('_', '-').substringBefore('-').lowercase()) {
        "en" -> "_en"
        "ja" -> "_ja"
        else -> ""
    }

fun localizedAssetName(base: String, localeTag: String): String =
    base + localeAssetSuffix(localeTag)

/** Bitmap candidates in lookup order: localized variant first, then the base Chinese asset. */
fun localizedAssetCandidates(base: String, localeTag: String): List<String> =
    listOf(localizedAssetName(base, localeTag), base).distinct()

data class LocalizedResources(val context: Context, val configuration: Configuration)

/** Creates a Context/Configuration bound to [languageTag]; shared by the root provider and dialogs. */
fun localizedResourcesForTag(
    base: Context,
    languageTag: String,
    baseConfig: Configuration = base.resources.configuration,
): LocalizedResources {
    val config = Configuration(baseConfig).apply {
        setLocale(Locale.forLanguageTag(languageTag))
    }
    return LocalizedResources(base.createConfigurationContext(config), config)
}

/**
 * Remember keys for [ProvideLocalized]. Live window geometry must participate so orientation and
 * size changes recreate localized resources instead of freezing the launch configuration.
 */
internal fun localizedResourcesRememberKey(
    baseKey: Any?,
    languageTag: String,
    orientation: Int,
    screenWidthDp: Int,
    screenHeightDp: Int,
    smallestScreenWidthDp: Int,
    densityDpi: Int,
    fontScale: Float,
    screenLayout: Int,
    uiMode: Int,
): List<Any?> = listOf(
    baseKey,
    languageTag,
    orientation,
    screenWidthDp,
    screenHeightDp,
    smallestScreenWidthDp,
    densityDpi,
    fontScale,
    screenLayout,
    uiMode,
)

fun localizedResources(
    base: Context,
    language: AppLanguage,
    systemTag: String?,
): LocalizedResources = localizedResourcesForTag(base, resolveLanguageTag(language, systemTag))

val LocalAppLocale = staticCompositionLocalOf { DEFAULT_LANGUAGE_TAG }

/**
 * Replaces the current Context/Configuration with [languageTag]. Dialogs and popups render in a
 * separate window subcomposition whose LocalContext is reset to the Activity; call this again
 * inside their content lambdas.
 */
@Composable
fun ProvideLocalized(languageTag: String, content: @Composable () -> Unit) {
    val base = LocalContext.current
    // rememberLauncherForActivityResult discovers the registry owner by walking the
    // ContextWrapper chain of LocalContext. The localized Context is a ContextImpl, so carry
    // the owner resolved before replacing LocalContext into the dialog/popup subcompositions.
    val registryOwner = LocalActivityResultRegistryOwner.current
    val currentConfig = LocalConfiguration.current
    val rememberKey = localizedResourcesRememberKey(
        baseKey = base,
        languageTag = languageTag,
        orientation = currentConfig.orientation,
        screenWidthDp = currentConfig.screenWidthDp,
        screenHeightDp = currentConfig.screenHeightDp,
        smallestScreenWidthDp = currentConfig.smallestScreenWidthDp,
        densityDpi = currentConfig.densityDpi,
        fontScale = currentConfig.fontScale,
        screenLayout = currentConfig.screenLayout,
        uiMode = currentConfig.uiMode,
    )
    val localized = remember(*rememberKey.toTypedArray()) {
        localizedResourcesForTag(base, languageTag, currentConfig)
    }
    if (registryOwner != null) {
        CompositionLocalProvider(
            LocalContext provides localized.context,
            LocalConfiguration provides localized.configuration,
            LocalAppLocale provides languageTag,
            LocalActivityResultRegistryOwner provides registryOwner,
            content = content,
        )
    } else {
        CompositionLocalProvider(
            LocalContext provides localized.context,
            LocalConfiguration provides localized.configuration,
            LocalAppLocale provides languageTag,
            content = content,
        )
    }
}
