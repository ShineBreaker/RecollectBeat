package io.recollectbeat.player

import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import android.provider.DocumentsContract
import android.util.Log
import android.widget.Toast
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.VolumeUp
import androidx.compose.material.icons.rounded.AutoAwesome
import androidx.compose.material.icons.rounded.BugReport
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.CreateNewFolder
import androidx.compose.material.icons.rounded.Equalizer
import androidx.compose.material.icons.rounded.FolderZip
import androidx.compose.material.icons.rounded.GraphicEq
import androidx.compose.material.icons.rounded.Language
import androidx.compose.material.icons.rounded.LibraryMusic
import androidx.compose.material.icons.rounded.MusicNote
import androidx.compose.material.icons.rounded.Palette
import androidx.compose.material.icons.rounded.PlayArrow
import androidx.compose.material.icons.rounded.Speed
import androidx.compose.material.icons.rounded.Timer
import androidx.compose.material.icons.rounded.TouchApp
import androidx.compose.material.icons.rounded.Tune
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONObject
import java.io.File
import kotlin.math.cos
import kotlin.math.roundToInt
import kotlin.math.sin

private const val CUSTOMIZE_TAG = "RecollectBeat"

/**
 * Import pipeline state shared by the Customize Library tab. Kept outside composition so a
 * running import survives closing and reopening Customize; `version` bumps on completion and
 * keys the inventory recount.
 */
internal object ImportCenter {
    val running = mutableStateMapOf<String, Boolean>()
    val results = mutableStateMapOf<String, UiText>()
    var version by mutableIntStateOf(0)
        private set

    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main)

    fun refreshInventory() {
        version++
    }

    /** Serial per key: a second pick for the same kind while one runs is dropped. */
    fun start(key: String, work: () -> UiText, onDone: (UiText) -> Unit = {}) {
        if (running[key] == true) return
        running[key] = true
        scope.launch {
            val text = withContext(Dispatchers.IO) {
                runCatching(work).getOrElse {
                    UiText.Res(
                        R.string.error_failed_reason,
                        listOf(UiText.Raw(it.message ?: it.javaClass.simpleName)),
                    )
                }
            }
            running[key] = false
            results[key] = text
            Log.i(CUSTOMIZE_TAG, "import $key: $text")
            refreshInventory()
            onDone(text)
        }
    }
}

private data class Inventory(val songCount: Int, val skinCount: Int, val hitCount: Int)

/** Appends up to two error details to an import result with a localized suffix template. */
private fun importResult(base: UiText, errors: List<UiText>): UiText = when (errors.size) {
    0 -> base
    1 -> UiText.Res(R.string.import_result_with_error, listOf(base, errors[0]))
    else -> UiText.Res(R.string.import_result_with_errors, listOf(base, errors[0], errors[1]))
}

private fun languageLabel(language: AppLanguage, context: Context): String =
    context.getString(
        when (language) {
            AppLanguage.System -> R.string.language_system
            AppLanguage.ZhCn -> R.string.language_name_zh_cn
            AppLanguage.En -> R.string.language_name_en
            AppLanguage.Ja -> R.string.language_name_ja
        },
    )

/**
 * Full-screen Customize Studio overlay (replaces the cramped stock `AlertDialog`).
 * Rendered in-tree above `SelectScreen` so `ProvideLocalized` and SAF
 * `LocalActivityResultRegistryOwner` remain completely intact.
 */
@Composable
fun CustomizeScreen(
    settings: PlayerSettings,
    onChange: (PlayerSettings) -> Unit,
    onLibraryChanged: () -> Unit,
    sfx: SfxPlayer?,
    onDismiss: () -> Unit,
    initialTab: CustomizeTab = CustomizeTab.Display,
    onClearBitmaps: () -> Unit = {},
) {
    var activeTab by remember(initialTab) { mutableStateOf(initialTab) }
    var previewExpanded by remember { mutableStateOf(true) }
    var studio by remember { mutableStateOf(false) }
    if (studio) {
        SkinWorkshop(settings, onClose = { studio = false })
        return
    }

    BackHandler(onBack = onDismiss)

    val bg = uiBitmap("bg_select")
    val closeBtnArt = uiBitmap("select_close_bt")
    val previewFocus = when (activeTab) {
        CustomizeTab.Display -> PreviewFocus.NotesAndText
        CustomizeTab.Judgement -> PreviewFocus.Hitbox
        else -> PreviewFocus.General
    }
    val showPreview = activeTab == CustomizeTab.Display ||
        activeTab == CustomizeTab.Judgement

    Box(
        Modifier
            .fillMaxSize()
            .background(GameTheme.NocturneDeep)
            .clickable(
                interactionSource = remember { MutableInteractionSource() },
                indication = null,
                onClick = {},
            ),
    ) {
        if (bg != null) {
            Image(
                bitmap = bg,
                contentDescription = null,
                modifier = Modifier.fillMaxSize(),
                contentScale = ContentScale.Crop,
                alpha = 0.28f,
            )
        }
        Box(
            Modifier
                .fillMaxSize()
                .background(
                    Brush.verticalGradient(
                        listOf(
                            GameTheme.NocturneDeep.copy(alpha = skinTokens.scrim ?: 0.85f),
                            skinTokens.color("surface_card", Color(0xFF0E1325)).copy(alpha = skinTokens.scrim ?: 0.93f),
                            GameTheme.NocturneDeep.copy(alpha = skinTokens.scrim ?: 0.96f),
                        ),
                    ),
                ),
        )

        val landscape = isLandscapeScreen()
        val safeV = symmetricVerticalSafePadding()
        val safe = screenSafePadding()

        val tabBody: @Composable () -> Unit = {
            if (activeTab == CustomizeTab.Display || activeTab == CustomizeTab.Library) {
                GameGlassButton(
                    label = stringResource(R.string.skin_workshop),
                    icon = Icons.Rounded.Palette, modifier = Modifier.fillMaxWidth(),
                    onClick = { studio = true },
                )
            }
            when (activeTab) {
                CustomizeTab.Display -> DisplayTabContent(settings, onChange, sfx)
                CustomizeTab.Audio -> AudioTabContent(settings, onChange)
                CustomizeTab.Judgement -> JudgementTabContent(settings, onChange)
                CustomizeTab.Library -> LibraryTabContent(onLibraryChanged, onClearBitmaps)
            }
            Spacer(Modifier.height(if (landscape) 6.dp else 12.dp))
        }

        val onTabSelect: (CustomizeTab) -> Unit = { tab ->
            if (tab != activeTab) {
                sfx?.play("cycle")
                activeTab = tab
            }
        }

        Column(
            Modifier
                .fillMaxSize()
                .then(
                    if (landscape) {
                        Modifier.padding(
                            start = safe.start,
                            end = safe.end,
                            top = safe.top,
                            bottom = safe.bottom,
                        )
                    } else {
                        Modifier.padding(top = safeV, bottom = safeV)
                    },
                ),
        ) {
            if (landscape) {
                // Full-height left-rail layout: vertical tabs on the left, live content on the right.
                Row(
                    modifier = Modifier
                        .fillMaxSize()
                        .padding(horizontal = 10.dp, vertical = 6.dp),
                    horizontalArrangement = Arrangement.spacedBy(10.dp),
                ) {
                    Column(
                        modifier = Modifier
                            .width(112.dp)
                            .fillMaxHeight()
                            .clip(RoundedCornerShape(16.dp))
                            .background(Color(0xA8080C18))
                            .padding(horizontal = 8.dp, vertical = 10.dp),
                        verticalArrangement = Arrangement.spacedBy(10.dp),
                    ) {
                        Row(
                            modifier = Modifier.fillMaxWidth(),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(6.dp),
                        ) {
                            Icon(
                                imageVector = Icons.Rounded.Tune,
                                contentDescription = null,
                                tint = GameTheme.GoldBright,
                                modifier = Modifier.size(18.dp),
                            )
                            Text(
                                text = stringResource(R.string.settings_title),
                                style = MaterialTheme.typography.titleMedium.copy(
                                    fontFamily = GameSerif,
                                    fontWeight = FontWeight.Bold,
                                ),
                                color = GameTheme.GoldBright,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                        }
                        CustomizeVerticalTabRail(
                            activeTab = activeTab,
                            onSelect = onTabSelect,
                            modifier = Modifier.weight(1f),
                        )
                        GameGlassButton(
                            label = stringResource(R.string.common_close),
                            onClick = onDismiss,
                            tone = GlassTone.Sapphire,
                            icon = Icons.Rounded.Close,
                            height = 36.dp,
                            modifier = Modifier.fillMaxWidth(),
                        )
                    }

                    if (showPreview) {
                        Row(
                            modifier = Modifier.weight(1f).fillMaxHeight(),
                            horizontalArrangement = Arrangement.spacedBy(10.dp),
                        ) {
                            PlayfieldPreviewStage(
                                settings = settings,
                                focus = previewFocus,
                                expanded = previewExpanded,
                                onToggleExpanded = {
                                    sfx?.play("cycle")
                                    previewExpanded = !previewExpanded
                                },
                                fillHeight = true,
                                modifier = Modifier.weight(0.47f).fillMaxHeight(),
                            )
                            val rightScrollState = rememberScrollState()
                            LaunchedEffect(activeTab) {
                                rightScrollState.scrollTo(0)
                            }
                            Column(
                                modifier = Modifier
                                    .weight(0.53f)
                                    .fillMaxHeight()
                                    .fadingVerticalScroll(rightScrollState),
                                verticalArrangement = Arrangement.spacedBy(10.dp),
                            ) {
                                tabBody()
                            }
                        }
                    } else {
                        Box(
                            modifier = Modifier.weight(1f).fillMaxHeight(),
                            contentAlignment = Alignment.TopCenter,
                        ) {
                            val bodyScrollState = rememberScrollState()
                            LaunchedEffect(activeTab) {
                                bodyScrollState.scrollTo(0)
                            }
                            Column(
                                modifier = Modifier
                                    .widthIn(max = 760.dp)
                                    .fillMaxWidth()
                                    .fillMaxHeight()
                                    .fadingVerticalScroll(bodyScrollState),
                                verticalArrangement = Arrangement.spacedBy(10.dp),
                            ) {
                                tabBody()
                            }
                        }
                    }
                }
            } else {
                // Top Studio Header
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .background(
                            Brush.verticalGradient(listOf(Color.Transparent, Color(0x88101528), Color.Transparent)),
                        )
                        .padding(horizontal = 16.dp, vertical = 10.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(10.dp),
                ) {
                    Icon(
                        imageVector = Icons.Rounded.Tune,
                        contentDescription = null,
                        tint = GameTheme.GoldBright,
                        modifier = Modifier.size(22.dp),
                    )
                    Column(Modifier.weight(1f)) {
                        Text(
                            text = stringResource(R.string.settings_title),
                            style = MaterialTheme.typography.titleLarge.copy(
                                fontFamily = GameSerif,
                                fontWeight = FontWeight.Bold,
                            ),
                            color = GameTheme.GoldBright,
                            maxLines = 1,
                        )
                    }
                    CloseStudioButton(
                        label = stringResource(R.string.common_close),
                        art = closeBtnArt,
                        onClick = onDismiss,
                    )
                }

                // 4-Tab Icon + Label Arcade Bar
                CustomizeTabBar(
                    activeTab = activeTab,
                    onSelect = onTabSelect,
                    modifier = Modifier.padding(horizontal = 12.dp, vertical = 8.dp),
                )

                // Pinned collapsible live preview monitor on visual/timing tabs
                if (showPreview) {
                    PlayfieldPreviewStage(
                        settings = settings,
                        focus = previewFocus,
                        expanded = previewExpanded,
                        onToggleExpanded = {
                            sfx?.play("cycle")
                            previewExpanded = !previewExpanded
                        },
                        modifier = Modifier.padding(horizontal = 14.dp, vertical = 2.dp),
                    )
                }

                // Tab Body
                val bodyScrollState = rememberScrollState()
                LaunchedEffect(activeTab) {
                    bodyScrollState.scrollTo(0)
                }
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .weight(1f)
                        .fadingVerticalScroll(bodyScrollState)
                        .padding(horizontal = 14.dp, vertical = 10.dp),
                    verticalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    tabBody()
                }
            }
        }
    }
}

@Composable
private fun CloseStudioButton(
    label: String,
    art: androidx.compose.ui.graphics.ImageBitmap?,
    onClick: () -> Unit,
) {
    if (art != null) {
        Box(
            modifier = Modifier
                .width(104.dp)
                .height(38.dp)
                .clickable(onClick = onClick),
            contentAlignment = Alignment.Center,
        ) {
            HorizontalNinePatchImage(
                bitmap = art,
                modifier = Modifier.fillMaxSize(),
            )
            Text(
                text = label,
                style = MaterialTheme.typography.labelLarge.copy(
                    fontFamily = GameSerif,
                    fontWeight = FontWeight.Bold,
                ),
                color = GameTheme.Gold98,
                maxLines = 1,
            )
        }
    } else {
        GameGlassButton(
            label = label,
            onClick = onClick,
            tone = GlassTone.Sapphire,
            icon = Icons.Rounded.Close,
            height = 36.dp,
        )
    }
}

@Composable
private fun CustomizeTabBar(
    activeTab: CustomizeTab,
    onSelect: (CustomizeTab) -> Unit,
    modifier: Modifier = Modifier,
    compact: Boolean = false,
) {
    val tabs = listOf(
        Triple(CustomizeTab.Display, Icons.Rounded.AutoAwesome, stringResource(R.string.settings_tab_display)),
        Triple(CustomizeTab.Audio, Icons.Rounded.MusicNote, stringResource(R.string.settings_tab_audio)),
        Triple(CustomizeTab.Judgement, Icons.Rounded.Timer, stringResource(R.string.settings_tab_judgement)),
        Triple(CustomizeTab.Library, Icons.Rounded.FolderZip, stringResource(R.string.settings_tab_import)),
    )
    val outerShape = RoundedCornerShape(14.dp)
    Row(
        modifier = modifier
            .fillMaxWidth()
            .clip(outerShape)
            .background(Color(0x8C080C18), outerShape)
            .padding(if (compact) 2.dp else 4.dp),
        horizontalArrangement = Arrangement.spacedBy(if (compact) 2.dp else 3.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        tabs.forEach { (tab, icon, label) ->
            val selected = tab == activeTab
            val shape = RoundedCornerShape(10.dp)
            val itemBg = if (selected) {
                Modifier.background(
                    Brush.verticalGradient(
                        listOf(
                            GameTheme.AmethystCore.copy(alpha = 0.82f),
                            GameTheme.AmethystDeep.copy(alpha = 0.90f),
                        ),
                    ),
                    shape,
                )
            } else {
                Modifier
            }
            if (compact) {
                Row(
                    modifier = Modifier
                        .weight(1f)
                        .clip(shape)
                        .then(itemBg)
                        .clickable(role = Role.Tab) { onSelect(tab) }
                        .padding(vertical = 4.dp, horizontal = 4.dp),
                    horizontalArrangement = Arrangement.spacedBy(4.dp, Alignment.CenterHorizontally),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Icon(
                        imageVector = icon,
                        contentDescription = null,
                        tint = if (selected) GameTheme.GoldBright else GameTheme.InkMuted,
                        modifier = Modifier.size(14.dp),
                    )
                    Text(
                        text = label,
                        style = MaterialTheme.typography.labelSmall.copy(
                            fontFamily = GameSerif,
                            fontSize = 11.sp,
                            fontWeight = if (selected) FontWeight.Bold else FontWeight.Normal,
                        ),
                        color = if (selected) GameTheme.Gold98 else GameTheme.InkMuted,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
            } else {
                Column(
                    modifier = Modifier
                        .weight(1f)
                        .clip(shape)
                        .then(itemBg)
                        .clickable(role = Role.Tab) { onSelect(tab) }
                        .padding(vertical = 7.dp, horizontal = 2.dp),
                    horizontalAlignment = Alignment.CenterHorizontally,
                    verticalArrangement = Arrangement.spacedBy(2.dp),
                ) {
                    Icon(
                        imageVector = icon,
                        contentDescription = null,
                        tint = if (selected) GameTheme.GoldBright else GameTheme.InkMuted,
                        modifier = Modifier.size(18.dp),
                    )
                    Text(
                        text = label,
                        style = MaterialTheme.typography.labelSmall.copy(
                            fontFamily = GameSerif,
                            fontSize = 11.sp,
                            fontWeight = if (selected) FontWeight.Bold else FontWeight.Normal,
                        ),
                        color = if (selected) GameTheme.Gold98 else GameTheme.InkMuted,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
            }
        }
    }
}

@Composable
private fun CustomizeVerticalTabRail(
    activeTab: CustomizeTab,
    onSelect: (CustomizeTab) -> Unit,
    modifier: Modifier = Modifier,
) {
    val tabs = listOf(
        Triple(CustomizeTab.Display, Icons.Rounded.AutoAwesome, stringResource(R.string.settings_tab_display)),
        Triple(CustomizeTab.Audio, Icons.Rounded.MusicNote, stringResource(R.string.settings_tab_audio)),
        Triple(CustomizeTab.Judgement, Icons.Rounded.Timer, stringResource(R.string.settings_tab_judgement)),
        Triple(CustomizeTab.Library, Icons.Rounded.FolderZip, stringResource(R.string.settings_tab_import)),
    )
    Column(
        modifier = modifier.fillMaxWidth(),
        verticalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        tabs.forEach { (tab, icon, label) ->
            val selected = tab == activeTab
            val itemShape = RoundedCornerShape(12.dp)
            val background = if (selected) {
                Brush.horizontalGradient(
                    listOf(
                        GameTheme.AmethystCore.copy(alpha = 0.78f),
                        GameTheme.AmethystDeep.copy(alpha = 0.56f),
                    ),
                )
            } else {
                Brush.horizontalGradient(listOf(Color.Transparent, Color.Transparent))
            }
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .height(42.dp)
                    .clip(itemShape)
                    .background(background, itemShape)
                    .clickable(role = Role.Tab) { onSelect(tab) }
                    .padding(start = 5.dp, end = 6.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(8.dp, Alignment.Start),
            ) {
                Box(
                    modifier = Modifier
                        .width(3.dp)
                        .height(18.dp)
                        .clip(RoundedCornerShape(2.dp))
                        .background(if (selected) GameTheme.GoldBright else Color.Transparent),
                )
                Icon(
                    imageVector = icon,
                    contentDescription = null,
                    tint = if (selected) GameTheme.GoldBright else GameTheme.InkMuted,
                    modifier = Modifier.size(18.dp),
                )
                Text(
                    text = label,
                    style = MaterialTheme.typography.labelMedium.copy(
                        fontFamily = GameSerif,
                        fontWeight = if (selected) FontWeight.Bold else FontWeight.Normal,
                    ),
                    color = if (selected) GameTheme.Gold98 else GameTheme.InkMuted,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Tab 2: Display
// ---------------------------------------------------------------------------

@Composable
private fun DisplayTabContent(
    settings: PlayerSettings,
    onChange: (PlayerSettings) -> Unit,
    sfx: SfxPlayer?,
) {
    val context = LocalContext.current
    val isPhone = PlayerSettings.isPhoneDevice(LocalConfiguration.current.smallestScreenWidthDp)
    val previewSkin = rememberPlayfieldSkin()

    GameSectionCard(
        title = stringResource(R.string.settings_section_landscape_track),
        icon = Icons.Rounded.Tune,
    ) {
        val tiltAngleEnabled = settings.tiltTrack && !settings.dualPlay
        Text(
            text = stringResource(R.string.settings_orientation_label),
            style = MaterialTheme.typography.bodyMedium.copy(fontFamily = GameSerif),
            color = GameTheme.InkLight,
        )
        GameSegmentedControl(
            options = ScreenOrientationMode.entries.map { mode -> mode to stringResource(mode.labelRes) },
            selected = settings.screenOrientation,
            onSelect = { mode ->
                sfx?.play("cycle")
                onChange(settings.copy(screenOrientation = mode))
            },
        )

        Text(
            text = stringResource(R.string.settings_hud_layout_label),
            style = MaterialTheme.typography.bodyMedium.copy(fontFamily = GameSerif),
            color = GameTheme.InkLight,
        )
        GameSegmentedControl(
            options = PlayHudLayout.entries.map { layout -> layout to stringResource(layout.labelRes) },
            selected = settings.playHudLayout,
            onSelect = { layout ->
                sfx?.play("cycle")
                onChange(settings.copy(playHudLayout = layout))
            },
        )

        SubtleDivider(Modifier.padding(vertical = 2.dp))

        GameSettingToggleRow(
            title = stringResource(R.string.play_track_tilt_toggle),
            checked = settings.tiltTrack,
            onCheckedChange = { enabled ->
                onChange(settings.copy(tiltTrack = enabled))
            },
            enabled = !settings.dualPlay,
        )
        if (settings.dualPlay) {
            Text(
                text = stringResource(R.string.play_track_tilt_hint_dual),
                style = MaterialTheme.typography.labelSmall.copy(fontFamily = GameSerif),
                color = GameTheme.OpponentBlueLight,
            )
        }

        Row(
            Modifier.fillMaxWidth().alpha(if (tiltAngleEnabled) 1f else 0.5f),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            Text(
                text = stringResource(R.string.play_track_tilt_angle),
                style = MaterialTheme.typography.bodyMedium.copy(fontFamily = GameSerif),
                color = GameTheme.InkLight,
                modifier = Modifier.weight(1f),
            )
            GameValuePill(text = "${settings.trackTiltDeg}°")
            val tiltResettable = tiltAngleEnabled && settings.trackTiltDeg != PlayerSettings.DEFAULT_TRACK_TILT_DEG
            Box(
                modifier = Modifier
                    .alpha(if (tiltResettable) 1f else 0.45f)
                    .clip(RoundedCornerShape(10.dp))
                    .background(GameTheme.AmethystCore.copy(alpha = 0.22f), RoundedCornerShape(10.dp))
                    .clickable(enabled = tiltResettable) {
                        sfx?.play("cycle")
                        onChange(settings.copy(trackTiltDeg = PlayerSettings.DEFAULT_TRACK_TILT_DEG))
                    }
                    .padding(horizontal = 8.dp, vertical = 3.dp),
            ) {
                Text(
                    text = stringResource(R.string.mod_rate_reset),
                    style = MaterialTheme.typography.labelSmall.copy(fontFamily = GameSerif, fontWeight = FontWeight.Bold),
                    color = GameTheme.Gold98,
                )
            }
        }
        GameSlider(
            value = settings.trackTiltDeg.toFloat(),
            onValueChange = { raw ->
                onChange(settings.copy(trackTiltDeg = raw.roundToInt().coerceIn(PlayerSettings.TRACK_TILT_MIN, PlayerSettings.TRACK_TILT_MAX)))
            },
            valueRange = PlayerSettings.TRACK_TILT_MIN.toFloat()..PlayerSettings.TRACK_TILT_MAX.toFloat(),
            enabled = tiltAngleEnabled,
        )

        Row(
            Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            Text(
                text = stringResource(R.string.play_track_lane_cover),
                style = MaterialTheme.typography.bodyMedium.copy(fontFamily = GameSerif),
                color = GameTheme.InkLight,
                modifier = Modifier.weight(1f),
            )
            GameValuePill(text = "${settings.laneCoverPercent}%")
            val coverResettable = settings.laneCoverPercent != PlayerSettings.DEFAULT_LANE_COVER_PERCENT
            Box(
                modifier = Modifier
                    .alpha(if (coverResettable) 1f else 0.45f)
                    .clip(RoundedCornerShape(10.dp))
                    .background(GameTheme.AmethystCore.copy(alpha = 0.22f), RoundedCornerShape(10.dp))
                    .clickable(enabled = coverResettable) {
                        sfx?.play("cycle")
                        onChange(settings.copy(laneCoverPercent = PlayerSettings.DEFAULT_LANE_COVER_PERCENT))
                    }
                    .padding(horizontal = 8.dp, vertical = 3.dp),
            ) {
                Text(
                    text = stringResource(R.string.mod_rate_reset),
                    style = MaterialTheme.typography.labelSmall.copy(fontFamily = GameSerif, fontWeight = FontWeight.Bold),
                    color = GameTheme.Gold98,
                )
            }
        }
        GameSlider(
            value = settings.laneCoverPercent.toFloat(),
            onValueChange = { raw ->
                onChange(settings.copy(laneCoverPercent = raw.roundToInt().coerceIn(PlayerSettings.LANE_COVER_MIN, PlayerSettings.LANE_COVER_MAX)))
            },
            valueRange = PlayerSettings.LANE_COVER_MIN.toFloat()..PlayerSettings.LANE_COVER_MAX.toFloat(),
        )

        Row(
            Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            Text(
                text = stringResource(R.string.play_track_scene_scale),
                style = MaterialTheme.typography.bodyMedium.copy(fontFamily = GameSerif),
                color = GameTheme.InkLight,
                modifier = Modifier.weight(1f),
            )
            GameValuePill(text = java.lang.String.format(java.util.Locale.ROOT, "%.2f×", settings.sceneScale))
            val scaleResettable = settings.sceneScale != PlayerSettings.DEFAULT_SCENE_SCALE
            Box(
                modifier = Modifier
                    .alpha(if (scaleResettable) 1f else 0.45f)
                    .clip(RoundedCornerShape(10.dp))
                    .background(GameTheme.AmethystCore.copy(alpha = 0.22f), RoundedCornerShape(10.dp))
                    .clickable(enabled = scaleResettable) {
                        sfx?.play("cycle")
                        onChange(settings.copy(sceneScale = PlayerSettings.DEFAULT_SCENE_SCALE))
                    }
                    .padding(horizontal = 8.dp, vertical = 3.dp),
            ) {
                Text(
                    text = stringResource(R.string.mod_rate_reset),
                    style = MaterialTheme.typography.labelSmall.copy(fontFamily = GameSerif, fontWeight = FontWeight.Bold),
                    color = GameTheme.Gold98,
                )
            }
        }
        GameSlider(
            value = settings.sceneScale,
            onValueChange = { raw ->
                onChange(settings.copy(sceneScale = raw.coerceIn(PlayerSettings.SCENE_SCALE_MIN, PlayerSettings.SCENE_SCALE_MAX)))
            },
            valueRange = PlayerSettings.SCENE_SCALE_MIN..PlayerSettings.SCENE_SCALE_MAX,
        )

        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.End) {
            GameGlassButton(
                label = stringResource(R.string.play_track_reset),
                tone = GlassTone.Sapphire,
                icon = Icons.Rounded.Tune,
                height = 32.dp,
                onClick = {
                    sfx?.play("cycle")
                    onChange(settings.resetTrackPerspective())
                },
            )
        }
    }

    GameSectionCard(
        title = stringResource(R.string.settings_section_notes),
        icon = Icons.Rounded.AutoAwesome,
    ) {
        // Built-in note shape selector backed directly by SkinStudio's v2 skin system.
        val noteScope = rememberCoroutineScope()
        val skinRev = SkinStudio.revision
        val activeSkin = remember(skinRev) { SkinStudio.active(context) }
        val skinProfile = remember(skinRev) { SkinStudio.profile() }
        val barPreset = remember(activeSkin) {
            activeSkin.skinItems("catalog")
                .firstOrNull { it.optString("id") == BUILTIN_BAR_PACK }
                ?.skinItems("presets")
                ?.firstOrNull { it.optString("id") == BUILTIN_BAR_PRESET }
        }
        val activeNoteSlots = skinProfile.skinMap("slots")
        val isRoundNotes = noteSkinSlots.all { activeNoteSlots.optString(it, DEFAULT_SKIN).let { r -> r.isEmpty() || r == DEFAULT_SKIN } }
        val isBarNotes = noteSkinSlots.all { activeNoteSlots.optString(it, "").startsWith("$BUILTIN_BAR_PACK#") }
        var switchingShape by remember { mutableStateOf(false) }
        val accentLight = if (settings.playColor == PlayColor.Blue || settings.dualPlay) GameTheme.OpponentBlueLight else GameTheme.LocalPinkLight
        val accentCore = if (settings.playColor == PlayColor.Blue || settings.dualPlay) GameTheme.OpponentBlue else GameTheme.LocalPink
        if (barPreset != null) {
            Text(
                stringResource(R.string.skin_note_shape),
                style = MaterialTheme.typography.bodyMedium.copy(
                    fontFamily = GameSerif,
                    fontWeight = FontWeight.SemiBold,
                ),
                color = GameTheme.InkLight,
            )
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                listOf(
                    Triple(true, isRoundNotes, stringResource(R.string.skin_note_shape_round)),
                    Triple(false, isBarNotes, stringResource(R.string.skin_note_shape_bar)),
                ).forEach { (round, selected, label) ->
                    val shape = RoundedCornerShape(10.dp)
                    Column(
                        modifier = Modifier
                            .weight(1f)
                            .clip(shape)
                            .background(
                                if (selected) GameTheme.AmethystCore.copy(alpha = 0.52f) else Color(0x66090D1A),
                                shape,
                            )
                            .clickable(enabled = !switchingShape && !selected) {
                                sfx?.play("cycle")
                                switchingShape = true
                                val target = if (round) JSONObject() else barPreset
                                noteScope.launch {
                                    try {
                                        withContext(Dispatchers.IO) {
                                            SkinStudio.apply(context, applySkinScope(skinProfile, target, noteSkinSlots))
                                        }
                                    } finally {
                                        switchingShape = false
                                    }
                                }
                            }
                            .padding(vertical = 8.dp, horizontal = 8.dp),
                        horizontalAlignment = Alignment.CenterHorizontally,
                        verticalArrangement = Arrangement.spacedBy(5.dp),
                    ) {
                        Canvas(Modifier.size(width = 44.dp, height = 22.dp)) {
                            if (round) {
                                val r = size.height * 0.44f
                                val c = Offset(size.width / 2f, size.height / 2f)
                                drawCircle(Brush.verticalGradient(listOf(accentLight, accentCore)), radius = r, center = c)
                                drawCircle(Color.White.copy(alpha = 0.72f), radius = r - 1.dp.toPx(), center = c, style = Stroke(width = 1.dp.toPx()))
                            } else {
                                val bw = size.width * 0.88f
                                val bh = size.height * 0.56f
                                val tl = Offset((size.width - bw) / 2f, (size.height - bh) / 2f)
                                val cr = CornerRadius(3.dp.toPx(), 3.dp.toPx())
                                drawRoundRect(Brush.verticalGradient(listOf(accentLight, accentCore)), topLeft = tl, size = Size(bw, bh), cornerRadius = cr)
                                drawRoundRect(Color.White.copy(alpha = 0.78f), topLeft = tl, size = Size(bw, bh), cornerRadius = cr, style = Stroke(width = 1.dp.toPx()))
                            }
                        }
                        Text(
                            label,
                            style = MaterialTheme.typography.labelMedium.copy(
                                fontFamily = GameSerif,
                                fontWeight = if (selected) FontWeight.Bold else FontWeight.Normal,
                            ),
                            color = if (selected) GameTheme.Gold98 else GameTheme.InkMuted,
                            maxLines = 1,
                        )
                    }
                }
            }
            if (!isRoundNotes && !isBarNotes) {
                Text(
                    stringResource(R.string.skin_note_shape_custom),
                    style = MaterialTheme.typography.bodySmall.copy(fontFamily = GameSerif),
                    color = GameTheme.InkMuted,
                )
            }
            SubtleDivider(Modifier.padding(vertical = 2.dp))
        }

        // Note size buttons (-3..+2 on phones, -3..+1 on tablets) using real skin note sprites
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
            Text(
                stringResource(R.string.settings_note_size_value, settings.noteSizeSteps),
                style = MaterialTheme.typography.bodyMedium.copy(
                    fontFamily = GameSerif,
                    fontWeight = FontWeight.SemiBold,
                ),
                color = GameTheme.InkLight,
                modifier = Modifier.weight(1f),
            )
            GameValuePill(text = "${(settings.noteScale(isPhone) * 100).roundToInt()}%")
        }
        Row(
            Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            for (step in PlayerSettings.NOTE_SIZE_MIN..PlayerSettings.noteSizeMax(isPhone)) {
                val selected = settings.noteSizeSteps == step
                val shape = RoundedCornerShape(10.dp)
                val noteDp = (14 + (step - PlayerSettings.NOTE_SIZE_MIN) * 2.8f).dp
                Column(
                    modifier = Modifier
                        .weight(1f)
                        .clip(shape)
                        .background(
                            if (selected) GameTheme.AmethystCore.copy(alpha = 0.52f) else Color(0x66090D1A),
                            shape,
                        )
                        .clickable {
                            sfx?.play("cycle")
                            onChange(settings.copy(noteSizeSteps = step))
                        }
                        .padding(vertical = 8.dp),
                    horizontalAlignment = Alignment.CenterHorizontally,
                    verticalArrangement = Arrangement.spacedBy(4.dp),
                ) {
                    Canvas(Modifier.size(28.dp)) {
                        val dia = noteDp.toPx()
                        val role = if (settings.playColor == PlayColor.Blue || settings.dualPlay) "tap_opponent" else "tap_local"
                        if (previewSkin == null || !drawSkinSprite(previewSkin, role, size.width / 2f, size.height / 2f, dia, dia, fitBounds = true)) {
                            drawCircle(
                                if (selected) GameTheme.GoldBright else GameTheme.LocalPinkLight,
                                radius = dia / 2f,
                                center = Offset(size.width / 2f, size.height / 2f),
                            )
                        }
                    }
                    Text(
                        if (step > 0) "+$step" else step.toString(),
                        style = MaterialTheme.typography.labelSmall.copy(
                            fontFamily = GameSerif,
                            fontWeight = if (selected) FontWeight.Bold else FontWeight.Normal,
                            fontFeatureSettings = "tnum",
                        ),
                        color = if (selected) GameTheme.Gold98 else GameTheme.InkMuted,
                    )
                }
            }
        }
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
            Text(
                stringResource(R.string.settings_note_size_min),
                style = MaterialTheme.typography.labelSmall.copy(fontFamily = GameSerif),
                color = GameTheme.InkMuted,
            )
            Text(
                stringResource(R.string.settings_note_size_hint),
                style = MaterialTheme.typography.labelSmall.copy(fontFamily = GameSerif),
                color = GameTheme.InkMuted,
            )
            Text(
                stringResource(if (isPhone) R.string.settings_note_size_max_phone else R.string.settings_note_size_max),
                style = MaterialTheme.typography.labelSmall.copy(fontFamily = GameSerif),
                color = GameTheme.InkMuted,
            )
        }

        SubtleDivider(Modifier.padding(vertical = 2.dp))

        // Judge text size
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
            Text(
                stringResource(R.string.settings_judge_text_size_value, settings.judgeTextSize),
                style = MaterialTheme.typography.bodyMedium.copy(fontFamily = GameSerif),
                color = GameTheme.InkLight,
                modifier = Modifier.weight(1f),
            )
            GameValuePill(text = "${settings.judgeTextSize}%")
        }
        GameSlider(
            value = settings.judgeTextSize.toFloat(),
            onValueChange = { raw ->
                onChange(
                    settings.copy(
                        judgeTextSize = raw.roundToInt().coerceIn(
                            PlayerSettings.JUDGE_TEXT_SIZE_MIN,
                            PlayerSettings.JUDGE_TEXT_SIZE_MAX,
                        ),
                    ),
                )
            },
            valueRange = PlayerSettings.JUDGE_TEXT_SIZE_MIN.toFloat()..PlayerSettings.JUDGE_TEXT_SIZE_MAX.toFloat(),
            steps = 14,
        )

        // Judge text position
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
            Text(
                stringResource(R.string.settings_judge_text_pos_value, settings.judgeTextPos),
                style = MaterialTheme.typography.bodyMedium.copy(fontFamily = GameSerif),
                color = GameTheme.InkLight,
                modifier = Modifier.weight(1f),
            )
            GameValuePill(text = "${settings.judgeTextPos}%")
        }
        GameSlider(
            value = settings.judgeTextPos.toFloat(),
            onValueChange = { raw ->
                onChange(
                    settings.copy(
                        judgeTextPos = raw.roundToInt().coerceIn(
                            PlayerSettings.JUDGE_TEXT_POS_MIN,
                            PlayerSettings.JUDGE_TEXT_POS_MAX,
                        ),
                    ),
                )
            },
            valueRange = PlayerSettings.JUDGE_TEXT_POS_MIN.toFloat()..PlayerSettings.JUDGE_TEXT_POS_MAX.toFloat(),
            steps = 11,
        )
        Text(
            stringResource(R.string.settings_judge_text_pos_hint),
            style = MaterialTheme.typography.bodySmall.copy(fontFamily = GameSerif),
            color = GameTheme.InkMuted,
        )

        GameSettingToggleRow(
            title = stringResource(R.string.settings_just_collection_marker),
            checked = settings.justCollection,
            onCheckedChange = { onChange(settings.copy(justCollection = it)) },
        )
    }


    GameSectionCard(
        title = stringResource(R.string.settings_section_effects),
        icon = Icons.Rounded.Palette,
    ) {
        Text(
            stringResource(R.string.settings_multi_fx),
            style = MaterialTheme.typography.bodyMedium.copy(
                fontFamily = GameSerif,
                fontWeight = FontWeight.SemiBold,
            ),
            color = GameTheme.InkLight,
        )
        Row(
            Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            ChordStyleCard(
                label = stringResource(R.string.settings_multi_fx_standard),
                classic = false,
                selected = !settings.multiFxClassic,
                skin = previewSkin,
                onClick = {
                    sfx?.play("cycle")
                    onChange(settings.copy(multiFxClassic = false))
                },
                modifier = Modifier.weight(1f),
            )
            ChordStyleCard(
                label = stringResource(R.string.settings_multi_fx_classic),
                classic = true,
                selected = settings.multiFxClassic,
                skin = previewSkin,
                onClick = {
                    sfx?.play("cycle")
                    onChange(settings.copy(multiFxClassic = true))
                },
                modifier = Modifier.weight(1f),
            )
        }

        GameSettingToggleRow(
            title = stringResource(R.string.settings_sim_beam),
            hint = stringResource(R.string.settings_sim_beam_hint),
            checked = settings.simBeam,
            onCheckedChange = { onChange(settings.copy(simBeam = it)) },
        )
        if (settings.simBeam) {
            Row(
                Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                Text(
                    stringResource(R.string.settings_beam_color),
                    style = MaterialTheme.typography.bodySmall.copy(fontFamily = GameSerif),
                    color = GameTheme.InkMuted,
                    modifier = Modifier.weight(1f),
                )
                listOf(
                    0xFFC833 to stringResource(R.string.settings_beam_gold),
                    0xFF4D9E to stringResource(R.string.settings_beam_pink),
                    0x53A8FF to stringResource(R.string.settings_beam_blue),
                    0xEEEEEE to stringResource(R.string.settings_beam_white),
                ).forEach { (rgb, label) ->
                    val swatch = Color(0xFF000000L or rgb.toLong())
                    val selected = settings.simBeamColor == rgb
                    Column(
                        horizontalAlignment = Alignment.CenterHorizontally,
                        verticalArrangement = Arrangement.spacedBy(2.dp),
                        modifier = Modifier.clickable(role = Role.RadioButton) {
                            sfx?.play("cycle")
                            onChange(settings.copy(simBeamColor = rgb))
                        },
                    ) {
                        Box(
                            Modifier
                                .size(28.dp)
                                .clip(CircleShape)
                                .background(swatch)
                                .border(
                                    width = if (selected) 2.2.dp else 1.dp,
                                    color = if (selected) GameTheme.Gold98 else Color.White.copy(alpha = 0.28f),
                                    shape = CircleShape,
                                ),
                        )
                        Text(
                            label,
                            style = MaterialTheme.typography.labelSmall.copy(fontFamily = GameSerif, fontSize = 10.sp),
                            color = if (selected) GameTheme.GoldBright else GameTheme.InkMuted,
                        )
                    }
                }
            }
        }

        SubtleDivider(Modifier.padding(vertical = 2.dp))

        GameSettingToggleRow(
            title = stringResource(R.string.settings_lane_guide),
            hint = stringResource(R.string.settings_lane_guide_hint),
            checked = settings.laneGuide,
            onCheckedChange = { onChange(settings.copy(laneGuide = it)) },
        )
        GameSettingToggleRow(
            title = stringResource(R.string.settings_alternate_lower_hits),
            checked = settings.alternateLowerHits,
            onCheckedChange = { onChange(settings.copy(alternateLowerHits = it)) },
        )
        GameSettingToggleRow(
            title = stringResource(R.string.settings_alternate_upper_hits),
            checked = settings.alternateUpperHits,
            onCheckedChange = { onChange(settings.copy(alternateUpperHits = it)) },
        )
    }

    GameSectionCard(
        title = stringResource(R.string.settings_section_stage),
        icon = Icons.Rounded.Language,
    ) {
        GameSettingToggleRow(
            title = stringResource(R.string.settings_cover_background),
            hint = stringResource(R.string.settings_cover_background_hint),
            checked = settings.coverBackgroundEnabled,
            onCheckedChange = { next -> onChange(settings.copy(coverBackgroundEnabled = next)) },
        )
        StageBackgroundTuningSliders(
            settings = settings,
            onChange = onChange,
            blurEnabled = settings.coverBackgroundEnabled,
        )
        val backgroundStyles = remember(ImportCenter.version) { scanAnimStyles(context, "gmbg", 3) }
        val bgOptions = listOf(-1 to context.getString(R.string.settings_background_default)) +
            backgroundStyles.map { it to context.getString(R.string.settings_style_number, it + 1) }
        if (bgOptions.size in 2..4) {
            Text(
                stringResource(R.string.settings_stage_background),
                style = MaterialTheme.typography.bodyMedium.copy(fontFamily = GameSerif),
                color = GameTheme.InkLight,
            )
            GameSegmentedControl(
                options = bgOptions,
                selected = settings.backgroundStyle,
                onSelect = { onChange(settings.copy(backgroundStyle = it)) },
            )
        } else {
            Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                Text(
                    stringResource(R.string.settings_stage_background),
                    style = MaterialTheme.typography.bodyMedium.copy(fontFamily = GameSerif),
                    color = GameTheme.InkLight,
                    modifier = Modifier.weight(1f),
                )
                SelectMenuButton(
                    value = bgOptions.firstOrNull { it.first == settings.backgroundStyle }?.second
                        ?: context.getString(R.string.settings_background_default),
                    options = bgOptions,
                    selected = settings.backgroundStyle,
                    onSelect = { onChange(settings.copy(backgroundStyle = it)) },
                )
            }
        }
        if (backgroundStyles.isEmpty()) {
            Text(
                stringResource(R.string.settings_stage_background_empty_hint),
                style = MaterialTheme.typography.bodySmall.copy(fontFamily = GameSerif),
                color = GameTheme.InkMuted,
            )
        }

        val frameStyles = remember(ImportCenter.version) { scanAnimStyles(context, "gmframe", 6) }
        val frameOptions = listOf(-1 to context.getString(R.string.settings_frame_none)) +
            frameStyles.map { it to context.getString(R.string.settings_style_number, it + 1) }
        if (frameOptions.size in 2..4) {
            Text(
                stringResource(R.string.settings_stage_frame),
                style = MaterialTheme.typography.bodyMedium.copy(fontFamily = GameSerif),
                color = GameTheme.InkLight,
            )
            GameSegmentedControl(
                options = frameOptions,
                selected = settings.frameStyle,
                onSelect = { onChange(settings.copy(frameStyle = it)) },
            )
        } else {
            Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                Text(
                    stringResource(R.string.settings_stage_frame),
                    style = MaterialTheme.typography.bodyMedium.copy(fontFamily = GameSerif),
                    color = GameTheme.InkLight,
                    modifier = Modifier.weight(1f),
                )
                SelectMenuButton(
                    value = frameOptions.firstOrNull { it.first == settings.frameStyle }?.second
                        ?: context.getString(R.string.settings_frame_none),
                    options = frameOptions,
                    selected = settings.frameStyle,
                    onSelect = { onChange(settings.copy(frameStyle = it)) },
                )
            }
        }
        if (frameStyles.isEmpty()) {
            Text(
                stringResource(R.string.settings_stage_frame_empty_hint),
                style = MaterialTheme.typography.bodySmall.copy(fontFamily = GameSerif),
                color = GameTheme.InkMuted,
            )
        }

        SubtleDivider(Modifier.padding(vertical = 2.dp))

        Text(
            stringResource(R.string.settings_language),
            style = MaterialTheme.typography.bodyMedium.copy(
                fontFamily = GameSerif,
                fontWeight = FontWeight.SemiBold,
            ),
            color = GameTheme.InkLight,
        )
        val langEntries = AppLanguage.entries.map { it to languageLabel(it, context) }
        Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
            langEntries.chunked(2).forEach { pair ->
                GameSegmentedControl(
                    options = pair,
                    selected = settings.language,
                    onSelect = { onChange(settings.copy(language = it)) },
                )
            }
        }
    }
}

@Composable
private fun ChordStyleCard(
    label: String,
    classic: Boolean,
    selected: Boolean,
    skin: PlayfieldSkinBundle?,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val shape = RoundedCornerShape(12.dp)
    Column(
        modifier = modifier
            .clip(shape)
            .background(
                if (selected) GameTheme.AmethystCore.copy(alpha = 0.34f) else Color(0x66090D1A),
                shape,
            )
            .clickable(role = Role.RadioButton, onClick = onClick)
            .padding(vertical = 10.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        Canvas(Modifier.size(46.dp)) {
            val c = Offset(size.width / 2f, size.height / 2f)
            val noteDia = size.minDimension * 0.48f
            val doujiRole = if (classic) "douji_ring_classic" else "douji_ring"
            val doujiDia = noteDia * (if (classic) 1.95f else 1.48f)
            val drewRing = skin != null && drawSkinSprite(
                skin,
                doujiRole,
                c.x,
                c.y,
                doujiDia,
                doujiDia,
                additive = classic,
            )
            if (!drewRing) {
                val r = noteDia / 2f
                if (classic) {
                    for (i in 0 until 8) {
                        val ang = i * (Math.PI / 4.0)
                        drawLine(
                            color = GameTheme.AmethystLight.copy(alpha = 0.85f),
                            start = Offset(c.x + (r * 0.9f * cos(ang)).toFloat(), c.y + (r * 0.9f * sin(ang)).toFloat()),
                            end = Offset(c.x + (r * 1.9f * cos(ang)).toFloat(), c.y + (r * 1.9f * sin(ang)).toFloat()),
                            strokeWidth = 1.6.dp.toPx(),
                        )
                    }
                } else {
                    drawCircle(GameTheme.DoujiGoldLight, radius = r * 1.55f, center = c, style = Stroke(width = 2.dp.toPx()))
                }
            }
            if (skin == null || !drawSkinSprite(skin, "tap_local", c.x, c.y, noteDia, noteDia)) {
                drawCircle(GameTheme.LocalPinkLight, radius = noteDia / 2f, center = c)
            }
        }
        Text(
            label,
            style = MaterialTheme.typography.labelMedium.copy(
                fontFamily = GameSerif,
                fontWeight = if (selected) FontWeight.Bold else FontWeight.Normal,
            ),
            color = if (selected) GameTheme.Gold98 else GameTheme.InkMuted,
        )
    }
}

// ---------------------------------------------------------------------------
// Tab 3: Audio
// ---------------------------------------------------------------------------

@Composable
private fun AudioTabContent(
    settings: PlayerSettings,
    onChange: (PlayerSettings) -> Unit,
) {
    val context = LocalContext.current
    val hitSounds = remember(ImportCenter.version) { scanHitSounds(context) }
    val defaultHitSound = stringResource(R.string.settings_hit_sound_default)
    val allPads = remember(hitSounds, defaultHitSound) {
        listOf("" to defaultHitSound) + hitSounds.map { it to it }
    }

    GameSectionCard(
        title = stringResource(R.string.settings_section_hit_pad),
        icon = Icons.Rounded.Equalizer,
    ) {
        Text(
            stringResource(R.string.settings_hit_pad_hint),
            style = MaterialTheme.typography.bodySmall.copy(fontFamily = GameSerif),
            color = GameTheme.InkMuted,
        )
        allPads.chunked(2).forEach { row ->
            Row(
                Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                row.forEach { (key, label) ->
                    val active = settings.hitSound == key
                    val shape = RoundedCornerShape(12.dp)
                    Row(
                        modifier = Modifier
                            .weight(1f)
                            .heightIn(min = 48.dp)
                            .clip(shape)
                            .background(
                                if (active) {
                                    Brush.verticalGradient(
                                        listOf(
                                            GameTheme.AmethystCore.copy(alpha = 0.78f),
                                            GameTheme.AmethystDeep.copy(alpha = 0.88f),
                                        ),
                                    )
                                } else {
                                    Brush.verticalGradient(
                                        listOf(Color(0x730D1324), Color(0x66090D1A)),
                                    )
                                },
                                shape,
                            )
                            .clickable {
                                HitSoundPreview.play(context, key)
                                if (settings.hitSound != key) onChange(settings.copy(hitSound = key))
                            }
                            .padding(horizontal = 12.dp, vertical = 10.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        Box(
                            Modifier
                                .size(26.dp)
                                .clip(CircleShape)
                                .background(
                                    if (active) GameTheme.GoldBright.copy(alpha = 0.25f) else Color.White.copy(alpha = 0.08f),
                                ),
                            contentAlignment = Alignment.Center,
                        ) {
                            Icon(
                                imageVector = if (active) Icons.Rounded.GraphicEq else Icons.Rounded.PlayArrow,
                                contentDescription = null,
                                tint = if (active) GameTheme.GoldBright else GameTheme.InkMuted,
                                modifier = Modifier.size(16.dp),
                            )
                        }
                        Text(
                            text = label,
                            style = MaterialTheme.typography.bodyMedium.copy(
                                fontFamily = GameSerif,
                                fontWeight = if (active) FontWeight.Bold else FontWeight.Normal,
                            ),
                            color = if (active) GameTheme.Gold98 else GameTheme.InkLight,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                            modifier = Modifier.weight(1f),
                        )
                    }
                }
                if (row.size == 1) Spacer(Modifier.weight(1f))
            }
        }
        if (hitSounds.isEmpty()) {
            Text(
                stringResource(R.string.settings_hit_sound_empty_hint),
                style = MaterialTheme.typography.bodySmall.copy(fontFamily = GameSerif),
                color = GameTheme.InkMuted,
            )
        }
    }

    GameSectionCard(
        title = stringResource(R.string.settings_section_mixer),
        icon = Icons.AutoMirrored.Rounded.VolumeUp,
    ) {
        GameSettingToggleRow(
            title = stringResource(R.string.settings_hit_sound),
            checked = settings.hitSfxEnabled,
            onCheckedChange = { onChange(settings.copy(hitSfxEnabled = it)) },
        )
        Row(
            Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            GameValuePill(
                text = settings.hitSfxVolume.toString(),
                accent = if (settings.hitSfxEnabled) GameTheme.GoldBright else GameTheme.InkMuted,
                modifier = Modifier.width(52.dp),
            )
            GameSlider(
                value = settings.hitSfxVolume.toFloat(),
                onValueChange = { raw ->
                    onChange(
                        settings.copy(
                            hitSfxVolume = raw.roundToInt().coerceIn(
                                PlayerSettings.SFX_VOLUME_MIN,
                                PlayerSettings.SFX_VOLUME_MAX,
                            ),
                        ),
                    )
                },
                valueRange = PlayerSettings.SFX_VOLUME_MIN.toFloat()..PlayerSettings.SFX_VOLUME_MAX.toFloat(),
                enabled = settings.hitSfxEnabled,
                modifier = Modifier.weight(1f),
            )
            Box(
                Modifier
                    .size(34.dp)
                    .clip(CircleShape)
                    .background(Color(0x88090D1A))
                    .clickable(enabled = settings.hitSfxEnabled) {
                        HitSoundPreview.play(context, settings.hitSound)
                    },
                contentAlignment = Alignment.Center,
            ) {
                Icon(
                    imageVector = Icons.Rounded.PlayArrow,
                    contentDescription = null,
                    tint = if (settings.hitSfxEnabled) GameTheme.GoldBright else GameTheme.InkMuted,
                    modifier = Modifier.size(18.dp),
                )
            }
        }

        SubtleDivider(Modifier.padding(vertical = 2.dp))

        GameSettingToggleRow(
            title = stringResource(R.string.settings_correct_sound),
            checked = settings.correctSfxEnabled,
            onCheckedChange = { onChange(settings.copy(correctSfxEnabled = it)) },
        )
        Row(
            Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            GameValuePill(
                text = settings.correctSfxVolume.toString(),
                accent = if (settings.correctSfxEnabled) GameTheme.GoldBright else GameTheme.InkMuted,
                modifier = Modifier.width(52.dp),
            )
            GameSlider(
                value = settings.correctSfxVolume.toFloat(),
                onValueChange = { raw ->
                    onChange(
                        settings.copy(
                            correctSfxVolume = raw.roundToInt().coerceIn(
                                PlayerSettings.SFX_VOLUME_MIN,
                                PlayerSettings.SFX_VOLUME_MAX,
                            ),
                        ),
                    )
                },
                valueRange = PlayerSettings.SFX_VOLUME_MIN.toFloat()..PlayerSettings.SFX_VOLUME_MAX.toFloat(),
                enabled = settings.correctSfxEnabled,
                modifier = Modifier.weight(1f),
            )
        }

        SubtleDivider(Modifier.padding(vertical = 2.dp))

        GameSettingToggleRow(
            title = stringResource(R.string.settings_ui_sounds),
            checked = settings.uiSounds,
            onCheckedChange = { onChange(settings.copy(uiSounds = it)) },
        )
    }
}

// ---------------------------------------------------------------------------
// Tab 4: Judgement & Calibration
// ---------------------------------------------------------------------------

@Composable
private fun JudgementTabContent(
    settings: PlayerSettings,
    onChange: (PlayerSettings) -> Unit,
) {
    val offsetMin = PlayerSettings.AUDIO_OFFSET_MIN
    val offsetMax = PlayerSettings.AUDIO_OFFSET_MAX
    val decrease10Desc = stringResource(R.string.settings_audio_offset_decrease_10)
    val decrease1Desc = stringResource(R.string.settings_audio_offset_decrease)
    val increase1Desc = stringResource(R.string.settings_audio_offset_increase)
    val increase10Desc = stringResource(R.string.settings_audio_offset_increase_10)
    val signedOffset = when {
        settings.audioOffsetMs > 0 -> "+${settings.audioOffsetMs} ms"
        else -> "${settings.audioOffsetMs} ms"
    }
    val offsetAccent = when {
        settings.audioOffsetMs > 0 -> GameTheme.LocalPinkLight
        settings.audioOffsetMs < 0 -> GameTheme.OpponentBlueLight
        else -> GameTheme.GoldBright
    }

    GameSectionCard(
        title = stringResource(R.string.settings_calibration_group),
        icon = Icons.Rounded.Timer,
        trailing = { GameValuePill(text = signedOffset, accent = offsetAccent) },
    ) {
        OffsetSyncDiagram(audioOffsetMs = settings.audioOffsetMs)

        // Centered oversized readout + 5-button precision console (−10, −1, Reset, +1, +10)
        Text(
            text = signedOffset,
            style = MaterialTheme.typography.headlineMedium.copy(
                fontFamily = GameSerif,
                fontWeight = FontWeight.Bold,
                fontFeatureSettings = "tnum",
            ),
            color = offsetAccent,
            textAlign = TextAlign.Center,
            modifier = Modifier.fillMaxWidth(),
        )
        Row(
            Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(6.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            StepperChip(
                label = "−10",
                enabled = settings.audioOffsetMs > offsetMin,
                modifier = Modifier
                    .weight(1f)
                    .semantics { contentDescription = decrease10Desc },
                onClick = {
                    onChange(settings.copy(audioOffsetMs = (settings.audioOffsetMs - 10).coerceIn(offsetMin, offsetMax)))
                },
            )
            StepperChip(
                label = "−1",
                enabled = settings.audioOffsetMs > offsetMin,
                modifier = Modifier
                    .weight(1f)
                    .semantics { contentDescription = decrease1Desc },
                onClick = {
                    onChange(settings.copy(audioOffsetMs = (settings.audioOffsetMs - 1).coerceIn(offsetMin, offsetMax)))
                },
            )
            StepperChip(
                label = stringResource(R.string.settings_audio_offset_reset),
                enabled = settings.audioOffsetMs != 0,
                emphasized = true,
                modifier = Modifier.weight(1.25f),
                onClick = { onChange(settings.copy(audioOffsetMs = 0)) },
            )
            StepperChip(
                label = "+1",
                enabled = settings.audioOffsetMs < offsetMax,
                modifier = Modifier
                    .weight(1f)
                    .semantics { contentDescription = increase1Desc },
                onClick = {
                    onChange(settings.copy(audioOffsetMs = (settings.audioOffsetMs + 1).coerceIn(offsetMin, offsetMax)))
                },
            )
            StepperChip(
                label = "+10",
                enabled = settings.audioOffsetMs < offsetMax,
                modifier = Modifier
                    .weight(1f)
                    .semantics { contentDescription = increase10Desc },
                onClick = {
                    onChange(settings.copy(audioOffsetMs = (settings.audioOffsetMs + 10).coerceIn(offsetMin, offsetMax)))
                },
            )
        }

        GameSlider(
            value = settings.audioOffsetMs.toFloat(),
            onValueChange = { raw ->
                onChange(settings.copy(audioOffsetMs = raw.roundToInt().coerceIn(offsetMin, offsetMax)))
            },
            valueRange = offsetMin.toFloat()..offsetMax.toFloat(),
            steps = 599,
            bipolarCenter = 0f,
        )
        Text(
            stringResource(R.string.settings_audio_offset_hint),
            style = MaterialTheme.typography.bodySmall.copy(fontFamily = GameSerif),
            color = GameTheme.InkMuted,
        )

        SubtleDivider(Modifier.padding(vertical = 2.dp))

    }

    GameSectionCard(
        title = stringResource(R.string.settings_section_hitbox),
        icon = Icons.Rounded.TouchApp,
        trailing = { GameValuePill(text = "${settings.judgeAreaPercent}%") },
    ) {
        Text(
            stringResource(R.string.settings_judge_area_value, settings.judgeAreaPercent),
            style = MaterialTheme.typography.bodyMedium.copy(fontFamily = GameSerif),
            color = GameTheme.InkLight,
        )
        GameSlider(
            value = settings.judgeAreaPercent.toFloat(),
            onValueChange = { raw ->
                onChange(
                    settings.copy(
                        judgeAreaPercent = raw.roundToInt().coerceIn(
                            PlayerSettings.JUDGE_AREA_MIN,
                            PlayerSettings.JUDGE_AREA_MAX,
                        ),
                    ),
                )
            },
            valueRange = PlayerSettings.JUDGE_AREA_MIN.toFloat()..PlayerSettings.JUDGE_AREA_MAX.toFloat(),
            steps = 19,
        )
        Text(
            stringResource(R.string.settings_judge_area_hint),
            style = MaterialTheme.typography.bodySmall.copy(fontFamily = GameSerif),
            color = GameTheme.InkMuted,
        )
        GameSettingToggleRow(
            title = stringResource(R.string.settings_judge_area_overlay),
            hint = stringResource(R.string.settings_judge_area_overlay_hint),
            checked = settings.judgeAreaOverlay,
            onCheckedChange = { onChange(settings.copy(judgeAreaOverlay = it)) },
        )
    }

    GameSectionCard(
        title = stringResource(R.string.settings_debug_group),
        icon = Icons.Rounded.BugReport,
    ) {
        GameSettingToggleRow(
            title = stringResource(R.string.settings_debug_mode),
            hint = stringResource(R.string.settings_debug_mode_hint),
            checked = settings.debugMode,
            onCheckedChange = { onChange(settings.copy(debugMode = it)) },
        )
    }
}

// ---------------------------------------------------------------------------
// Tab 5: Library & Import
// ---------------------------------------------------------------------------

@Composable
private fun LibraryTabContent(
    onLibraryChanged: () -> Unit,
    onClearBitmaps: () -> Unit,
) {
    val context = LocalContext.current
    val zipMime = arrayOf("application/zip", "application/octet-stream", "*/*")
    val rootFolderLabel = stringResource(R.string.folder_unclassified)

    var classifyKey by remember { mutableStateOf(ClassifyKey.Tags) }
    var targetChoice by remember { mutableStateOf("auto") }
    var newFolderName by remember { mutableStateOf("") }

    val library = songIndex.library
    val existingFolders = remember(library) { library?.folders.orEmpty().map { it.name } }
    val inventory = produceState<Inventory?>(
        initialValue = null,
        ImportCenter.version,
        library?.songCount,
        SkinStudio.revision,
    ) {
        value = withContext(Dispatchers.IO) {
            val songCount = library?.songCount ?: 0
            val skinCount = SkinStudio.atlasDir(context).walk().count { it.isFile }
            val hitRoot = File(sfxDir(context), "hit")
            val hitCount = hitRoot.listFiles()?.size ?: 0
            Inventory(songCount, skinCount, hitCount)
        }
    }.value

    val importTarget: ImportTarget = when {
        targetChoice == "root" -> ImportTarget.Root
        targetChoice == "new" -> ImportTarget.Folder(newFolderName.trim())
        targetChoice.startsWith("folder:") -> ImportTarget.Folder(targetChoice.removePrefix("folder:"))
        else -> ImportTarget.Auto(classifyKey)
    }
    val newFolderInvalid = targetChoice == "new" && !isValidFolderName(newFolderName.trim())

    // Launchers kept inside the in-tree CustomizeScreen overlay so registry owner is valid
    val treeImporter = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocumentTree()) { uri ->
        if (uri != null) {
            ImportCenter.start(
                "songsDir",
                work = {
                    val r = importTree(context, uri, songsDir(context), importTarget)
                    importResult(UiText.Res(R.string.import_result_songs, listOf(r.songs, r.files)), r.errors)
                },
                onDone = { onLibraryChanged() },
            )
        }
    }
    val zipSongImporter = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        if (uri != null) {
            ImportCenter.start(
                "songsZip",
                work = {
                    val r = importZip(context, uri, songsDir(context), importTarget)
                    importResult(UiText.Res(R.string.import_result_songs, listOf(r.songs, r.files)), r.errors)
                },
                onDone = { onLibraryChanged() },
            )
        }
    }
    val skinZipImporter = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        if (uri != null) {
            ImportCenter.start(
                "skin",
                work = {
                    val files = SkinStudio.import(context, uri)
                    UiText.Plural(R.plurals.import_result_files, files, listOf(files))
                },
                onDone = { onClearBitmaps() },
            )
        }
    }
    val sfxZipImporter = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        if (uri != null) {
            ImportCenter.start(
                "sfx",
                work = {
                    val r = importSfxZip(context, uri, sfxDir(context))
                    importResult(UiText.Plural(R.plurals.import_result_files, r.files, listOf(r.files)), r.errors)
                },
            )
        }
    }
    val dataFolderLauncher = rememberLauncherForActivityResult(ActivityResultContracts.StartActivityForResult()) {
        ImportCenter.refreshInventory()
        onLibraryChanged()
        ImportCenter.start(
            "skin",
            work = {
                SkinStudio.reload(context)
                UiText.Res(R.string.skin_done)
            },
            onDone = { onClearBitmaps() },
        )
    }
    fun openDataFolder() {
        val rootUri = DocumentsContract.buildRootUri(
            context.packageName + ".data",
            UserDataDocumentsProvider.ROOT_ID,
        )
        val intent = Intent(Intent.ACTION_VIEW).apply {
            setDataAndType(rootUri, DocumentsContract.Root.MIME_TYPE_ITEM)
            addCategory(Intent.CATEGORY_DEFAULT)
        }
        try {
            dataFolderLauncher.launch(intent)
        } catch (_: ActivityNotFoundException) {
            Toast.makeText(context, R.string.data_folder_unavailable, Toast.LENGTH_LONG).show()
        }
    }

    // Inventory Dashboard Row (3 glass stat tiles)
    Row(
        Modifier.fillMaxWidth(),
        horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        InventoryStatTile(
            icon = Icons.Rounded.LibraryMusic,
            count = inventory?.songCount?.toString() ?: "—",
            label = stringResource(R.string.settings_inventory_songs),
            accent = GameTheme.GoldBright,
            modifier = Modifier.weight(1f),
        )
        InventoryStatTile(
            icon = Icons.Rounded.Palette,
            count = inventory?.skinCount?.toString() ?: "—",
            label = stringResource(R.string.settings_inventory_skin),
            accent = GameTheme.AmethystLight,
            modifier = Modifier.weight(1f),
        )
        InventoryStatTile(
            icon = Icons.Rounded.GraphicEq,
            count = inventory?.hitCount?.toString() ?: "—",
            label = stringResource(R.string.settings_inventory_sfx),
            accent = GameTheme.OpponentBlueLight,
            modifier = Modifier.weight(1f),
        )
    }

    // 2×2 Import Asset Tiles
    GameSectionCard(
        title = stringResource(R.string.settings_section_import_actions),
        icon = Icons.Rounded.FolderZip,
    ) {
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            ImportTile(
                icon = Icons.Rounded.CreateNewFolder,
                label = stringResource(R.string.import_row_songs_dir),
                running = ImportCenter.running["songsDir"] == true,
                enabled = !newFolderInvalid,
                accent = GameTheme.GoldBright,
                onClick = { treeImporter.launch(null) },
                modifier = Modifier.weight(1f),
            )
            ImportTile(
                icon = Icons.Rounded.LibraryMusic,
                label = stringResource(R.string.import_row_songs_zip),
                running = ImportCenter.running["songsZip"] == true,
                enabled = !newFolderInvalid,
                accent = GameTheme.LocalPinkLight,
                onClick = { zipSongImporter.launch(zipMime) },
                modifier = Modifier.weight(1f),
            )
        }
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            ImportTile(
                icon = Icons.Rounded.Palette,
                label = stringResource(R.string.import_row_skin),
                running = ImportCenter.running["skin"] == true,
                enabled = true,
                accent = GameTheme.AmethystLight,
                onClick = { skinZipImporter.launch(zipMime) },
                modifier = Modifier.weight(1f),
            )
            ImportTile(
                icon = Icons.Rounded.GraphicEq,
                label = stringResource(R.string.import_row_sfx),
                running = ImportCenter.running["sfx"] == true,
                enabled = true,
                accent = GameTheme.OpponentBlueLight,
                onClick = { sfxZipImporter.launch(zipMime) },
                modifier = Modifier.weight(1f),
            )
        }

        // Inline result banners for any completed import
        listOf("songsDir", "songsZip", "skin", "sfx").forEach { key ->
            ImportCenter.results[key]?.let { result ->
                Box(
                    Modifier
                        .fillMaxWidth()
                        .clip(RoundedCornerShape(10.dp))
                        .background(Color(0x80090D1A))
                        .padding(horizontal = 10.dp, vertical = 7.dp),
                ) {
                    Text(
                        result.resolve(context),
                        style = MaterialTheme.typography.bodySmall.copy(fontFamily = GameSerif),
                        color = GameTheme.InkLight,
                    )
                }
            }
        }
        Text(
            stringResource(R.string.import_overwrite_hint),
            style = MaterialTheme.typography.bodySmall.copy(fontFamily = GameSerif),
            color = GameTheme.InkMuted,
        )
    }

    GameSectionCard(
        title = stringResource(R.string.settings_section_data_access),
        icon = Icons.Rounded.CreateNewFolder,
    ) {
        Text(
            stringResource(R.string.settings_data_access_hint),
            style = MaterialTheme.typography.bodySmall.copy(fontFamily = GameSerif),
            color = GameTheme.InkMuted,
        )
        ImportTile(
            icon = Icons.Rounded.CreateNewFolder,
            label = stringResource(R.string.settings_open_data_folder),
            running = false,
            enabled = true,
            accent = GameTheme.GoldBright,
            onClick = ::openDataFolder,
            modifier = Modifier.fillMaxWidth(),
        )
    }

    // Folders & Library Organization
    GameSectionCard(
        title = stringResource(R.string.settings_section_library_rules),
        icon = Icons.Rounded.Tune,
    ) {
        Text(
            stringResource(R.string.import_classify_by),
            style = MaterialTheme.typography.bodyMedium.copy(
                fontFamily = GameSerif,
                fontWeight = FontWeight.SemiBold,
            ),
            color = GameTheme.InkLight,
        )
        GameSegmentedControl(
            options = ClassifyKey.entries.map { it to context.getString(it.labelRes) },
            selected = classifyKey,
            onSelect = { classifyKey = it },
        )

        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
            Text(
                stringResource(R.string.import_target),
                style = MaterialTheme.typography.bodyMedium.copy(fontFamily = GameSerif),
                color = GameTheme.InkLight,
                modifier = Modifier.weight(1f),
            )
            val options = buildList {
                add("auto" to context.getString(R.string.import_target_auto))
                add("root" to rootFolderLabel)
                existingFolders.forEach { add("folder:$it" to it) }
                add("new" to context.getString(R.string.import_target_new_folder))
            }
            SelectMenuButton(
                value = options.firstOrNull { it.first == targetChoice }?.second
                    ?: context.getString(R.string.import_target_auto),
                options = options,
                selected = targetChoice,
                onSelect = { targetChoice = it },
            )
        }

        if (targetChoice == "new") {
            GameTextInput(
                value = newFolderName,
                onValueChange = { newFolderName = it },
                label = stringResource(R.string.import_new_folder_name),
                isError = newFolderInvalid,
                modifier = Modifier.fillMaxWidth(),
            )
            if (newFolderInvalid) {
                Text(
                    stringResource(R.string.import_new_folder_invalid, rootFolderLabel),
                    style = MaterialTheme.typography.bodySmall.copy(fontFamily = GameSerif),
                    color = GameTheme.DangerRed,
                )
            }
        }

        val organizing = ImportCenter.running["organize"] == true
        if (organizing) {
            Row(
                Modifier.fillMaxWidth().padding(vertical = 8.dp),
                horizontalArrangement = Arrangement.Center,
                verticalAlignment = Alignment.CenterVertically,
            ) {
                CircularProgressIndicator(
                    modifier = Modifier.size(20.dp),
                    strokeWidth = 2.dp,
                    color = GameTheme.GoldBright,
                )
            }
        } else {
            GameGlassButton(
                label = stringResource(R.string.import_organize),
                tone = GlassTone.GoldOutline,
                enabled = !newFolderInvalid,
                modifier = Modifier.fillMaxWidth(),
                onClick = {
                    ImportCenter.start(
                        "organize",
                        work = {
                            val r = organizeLibrary(songsDir(context), classifyKey)
                            importResult(
                                UiText.Res(
                                    R.string.import_organize_result,
                                    listOf(UiText.Res(classifyKey.labelRes), r.moved, r.stayed),
                                ),
                                r.errors,
                            )
                        },
                        onDone = { onLibraryChanged() },
                    )
                },
            )
        }
        val organizeResult = ImportCenter.results["organize"]
        Text(
            text = organizeResult?.resolve(context) ?: stringResource(R.string.import_organize_hint),
            style = MaterialTheme.typography.bodySmall.copy(fontFamily = GameSerif),
            color = GameTheme.InkMuted,
        )
    }
}

@Composable
private fun InventoryStatTile(
    icon: ImageVector,
    count: String,
    label: String,
    accent: Color,
    modifier: Modifier = Modifier,
) {
    val shape = RoundedCornerShape(16.dp)
    Column(
        modifier = modifier
            .clip(shape)
            .background(Color(0xA6141C34), shape)
            .padding(vertical = 12.dp, horizontal = 8.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(2.dp),
    ) {
        Icon(imageVector = icon, contentDescription = null, tint = accent, modifier = Modifier.size(18.dp))
        Text(
            text = count,
            style = MaterialTheme.typography.titleLarge.copy(
                fontFamily = GameSerif,
                fontWeight = FontWeight.Bold,
                fontFeatureSettings = "tnum",
            ),
            color = GameTheme.Gold98,
            maxLines = 1,
        )
        Text(
            text = label,
            style = MaterialTheme.typography.labelSmall.copy(fontFamily = GameSerif),
            color = GameTheme.InkMuted,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
    }
}

@Composable
private fun ImportTile(
    icon: ImageVector,
    label: String,
    running: Boolean,
    enabled: Boolean,
    accent: Color,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val shape = RoundedCornerShape(12.dp)
    Column(
        modifier = modifier
            .heightIn(min = 74.dp)
            .alpha(if (enabled) 1f else 0.42f)
            .clip(shape)
            .background(accent.copy(alpha = 0.14f), shape)
            .clickable(enabled = enabled && !running, role = Role.Button, onClick = onClick)
            .padding(horizontal = 10.dp, vertical = 10.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(6.dp, Alignment.CenterVertically),
    ) {
        if (running) {
            CircularProgressIndicator(modifier = Modifier.size(22.dp), strokeWidth = 2.dp, color = accent)
        } else {
            Icon(imageVector = icon, contentDescription = null, tint = accent, modifier = Modifier.size(24.dp))
        }
        Text(
            text = label,
            style = MaterialTheme.typography.labelMedium.copy(
                fontFamily = GameSerif,
                fontWeight = FontWeight.SemiBold,
            ),
            color = GameTheme.InkLight,
            textAlign = TextAlign.Center,
            maxLines = 2,
            overflow = TextOverflow.Ellipsis,
        )
    }
}

@Composable
private fun StepperChip(
    label: String,
    enabled: Boolean,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    emphasized: Boolean = false,
) {
    val shape = RoundedCornerShape(10.dp)
    Box(
        modifier = modifier
            .heightIn(min = 36.dp)
            .alpha(if (enabled) 1f else 0.4f)
            .clip(shape)
            .background(
                if (emphasized) {
                    Brush.verticalGradient(listOf(GameTheme.AmethystCore.copy(alpha = 0.8f), GameTheme.AmethystDeep))
                } else {
                    Brush.verticalGradient(listOf(Color(0x991C2540), Color(0x9912192E)))
                },
                shape,
            )
            .clickable(enabled = enabled, role = Role.Button, onClick = onClick)
            .padding(horizontal = 10.dp, vertical = 6.dp),
        contentAlignment = Alignment.Center,
    ) {
        Text(
            text = label,
            style = MaterialTheme.typography.labelMedium.copy(
                fontFamily = GameSerif,
                fontWeight = FontWeight.Bold,
                fontFeatureSettings = "tnum",
            ),
            color = if (emphasized) GameTheme.Gold98 else GameTheme.GoldBright,
            maxLines = 1,
        )
    }
}

@Composable
private fun StageBackgroundTuningSliders(
    settings: PlayerSettings,
    onChange: (PlayerSettings) -> Unit,
    blurEnabled: Boolean,
 ) {
    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
        Text(
            text = stringResource(R.string.settings_bg_brightness),
            style = MaterialTheme.typography.bodyMedium.copy(fontFamily = GameSerif),
            color = GameTheme.InkLight,
            modifier = Modifier.weight(1f),
        )
        GameValuePill(text = "${(settings.bgBrightness * 100f).roundToInt()}%")
    }
    GameSlider(
        value = settings.bgBrightness,
        onValueChange = { raw ->
            onChange(settings.copy(bgBrightness = raw.coerceIn(PlayerSettings.BG_BRIGHTNESS_MIN, PlayerSettings.BG_BRIGHTNESS_MAX)))
        },
        valueRange = PlayerSettings.BG_BRIGHTNESS_MIN..PlayerSettings.BG_BRIGHTNESS_MAX,
    )

    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
        Text(
            text = stringResource(R.string.settings_bg_blur),
            style = MaterialTheme.typography.bodyMedium.copy(fontFamily = GameSerif),
            color = GameTheme.InkLight,
            modifier = Modifier.weight(1f),
        )
        GameValuePill(text = "${settings.bgBlur}")
    }
    GameSlider(
        value = settings.bgBlur.toFloat(),
        onValueChange = { raw ->
            val next = raw.roundToInt().coerceIn(PlayerSettings.BG_BLUR_MIN, PlayerSettings.BG_BLUR_MAX)
            if (next != settings.bgBlur) onChange(settings.copy(bgBlur = next))
        },
        valueRange = PlayerSettings.BG_BLUR_MIN.toFloat()..PlayerSettings.BG_BLUR_MAX.toFloat(),
        steps = PlayerSettings.BG_BLUR_MAX - PlayerSettings.BG_BLUR_MIN - 1,
        enabled = blurEnabled,
    )

    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
        Text(
            text = stringResource(R.string.settings_stage_opacity),
            style = MaterialTheme.typography.bodyMedium.copy(fontFamily = GameSerif),
            color = GameTheme.InkLight,
            modifier = Modifier.weight(1f),
        )
        GameValuePill(text = "${(settings.stageOpacity * 100f).roundToInt()}%")
    }
    GameSlider(
        value = settings.stageOpacity,
        onValueChange = { raw ->
            onChange(settings.copy(stageOpacity = raw.coerceIn(PlayerSettings.STAGE_OPACITY_MIN, PlayerSettings.STAGE_OPACITY_MAX)))
        },
        valueRange = PlayerSettings.STAGE_OPACITY_MIN..PlayerSettings.STAGE_OPACITY_MAX,
    )
}
