package io.recollectbeat.player

import android.content.Intent
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringArrayResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.core.content.FileProvider
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONObject
import java.io.File

private typealias StudioAction = (() -> Unit) -> Unit

@Composable
internal fun SkinWorkshop(
    settings: PlayerSettings,
    onChangeSettings: (PlayerSettings) -> Unit = {},
    onClose: () -> Unit,
) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    var tab by rememberSaveable { mutableIntStateOf(0) }
    var edit by rememberSaveable { mutableStateOf<String?>(null) }
    var busy by remember { mutableStateOf(false) }
    var status by remember { mutableStateOf("") }
    var refresh by remember { mutableIntStateOf(0) }
    val revision = SkinStudio.revision
    val active = remember(revision, edit) { SkinStudio.active(context) }
    val profile = remember(revision) { SkinStudio.profile() }
    val packs = remember(active) { active.skinItems("catalog") }
    val builtinBarPresetLabel = stringResource(R.string.skin_builtin_bar_preset)
    val presets = remember(packs, builtinBarPresetLabel) {
        packs.flatMap { pack ->
            val packId = pack.getString("id")
            pack.skinItems("presets").map { preset ->
                packPreset(pack, preset).also {
                    if (packId == BUILTIN_BAR_PACK && preset.optString("id") == BUILTIN_BAR_PRESET) {
                        it.put("name", builtinBarPresetLabel)
                    }
                }
            }
        }
    }
    val library by produceState(StudioLibrary(), refresh, revision) {
        value = withContext(Dispatchers.IO) { SkinStudio.library(context) }
    }
    val run: StudioAction = { work ->
        if (!busy) {
            busy = true
            status = ""
            scope.launch {
                try {
                    withContext(Dispatchers.IO) { work() }
                    refresh++
                    status = context.getString(R.string.skin_done)
                } catch (error: Exception) {
                    status = error.message ?: error.javaClass.simpleName
                } finally {
                    busy = false
                }
            }
        }
    }
    val apply: (JSONObject) -> Unit = { next -> run { SkinStudio.apply(context, next) } }
    val importer = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        if (uri != null) run { SkinStudio.import(context, uri) }
    }
    BackHandler { if (edit != null) edit = null else onClose() }
    val safe = screenSafePadding()
    val wide = isLandscapeScreen()
    var expanded by rememberSaveable { mutableStateOf(true) }
    val preview: @Composable (Modifier) -> Unit = { modifier ->
        PlayfieldPreviewStage(settings, PreviewFocus.NotesAndText, expanded, { expanded = !expanded }, modifier, wide)
    }
    val content: @Composable (Modifier) -> Unit = { modifier ->
        Column(modifier, verticalArrangement = Arrangement.spacedBy(6.dp)) {
            val tabLabels = listOf(
                stringResource(R.string.skin_mix),
                stringResource(R.string.skin_presets),
                stringResource(R.string.skin_packs),
                stringResource(R.string.skin_layouts),
            )
            SkinPillChoices(
                values = tabLabels.indices.map { it.toString() },
                current = tab.toString(),
                labelOf = { tabLabels[it.toInt()] },
                onSelect = { tab = it.toInt() },
            )
            key(tab) {
                Column(Modifier.fillMaxWidth().weight(1f).verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    when (tab) {
                        0 -> SkinMixer(settings, onChangeSettings, profile, packs, presets, apply) { tab = 3 }
                        1 -> PresetManager(profile, library, presets, packs, run, apply)
                        2 -> {
                            GameGlassButton(stringResource(R.string.skin_import), { importer.launch(arrayOf("*/*")) }, Modifier.fillMaxWidth())
                            GameGlassButton(stringResource(R.string.skin_restore), { apply(JSONObject()) }, Modifier.fillMaxWidth(), GlassTone.GoldOutline)
                            var imageSlot by rememberSaveable { mutableStateOf("note.tap") }
                            val imagePicker = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
                                if (uri != null) run { SkinStudio.importImage(context, uri, imageSlot) }
                            }
                            GameSectionCard(stringResource(R.string.skin_image)) {
                                val labels = stringArrayResource(R.array.skin_slots)
                                SkinPillChoices(
                                    values = looseSkinRoles.keys.toList(),
                                    current = imageSlot,
                                    labelOf = { slot -> labels[skinSlots.indexOf(slot)] },
                                    onSelect = { imageSlot = it },
                                )
                                GameGlassButton("PNG · WebP", { imagePicker.launch(arrayOf("image/png", "image/webp")) }, Modifier.fillMaxWidth())
                            }
                            val used by produceState(referencedPacks(profile), profile) {
                                value = referencedPacks(profile) + withContext(Dispatchers.IO) {
                                    runCatching { referencedPacks(SkinStudio.snapshot(context)) }.getOrDefault(emptySet())
                                }
                            }
                            packs.forEach { pack ->
                                val id = pack.getString("id")
                                val bundled = isBundledSkinPack(id)
                                val displayName = if (id == BUILTIN_BAR_PACK) builtinBarPresetLabel else pack.getString("name")
                                val previewItems = remember(pack) { packPreviewItems(pack) }
                                GameSectionCard(displayName) {
                                    SkinPreviewStrip(previewItems)
                                    if (bundled) Text(stringResource(R.string.skin_bundled_badge), color = GameTheme.InkMuted)
                                    Row {
                                        TextButton({ apply(JSONObject().put("base", id)) }) { Text(stringResource(R.string.skin_load)) }
                                        if (!bundled) {
                                            TextButton({ run { SkinStudio.enablePack(context, id, false) } }, enabled = id !in used) {
                                                Text(stringResource(if (id in used) R.string.skin_in_use else R.string.skin_disable))
                                            }
                                        }
                                    }
                                }
                            }
                            library.disabled.forEach { id ->
                                TextButton({ run { SkinStudio.enablePack(context, id, true) } }) {
                                    Text("${stringResource(R.string.skin_enable)} · $id")
                                }
                            }
                            val warnings = active.optJSONArray("warnings")
                            if (warnings != null) for (i in 0 until warnings.length()) Text(warnings.getString(i), color = GameTheme.GoldBright)
                        }
                        3 -> LayoutPicker(profile, presets, apply) { edit = it }
                    }
                    Spacer(Modifier.height(12.dp))
                }
            }
        }
    }
    Box(Modifier.fillMaxSize().background(GameTheme.NocturneDeep).clickable(onClick = {})) {
        Column(Modifier.fillMaxSize().padding(safe.start + 10.dp, safe.top, safe.end + 10.dp, safe.bottom)) {
            Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                Text(stringResource(R.string.skin_workshop), Modifier.weight(1f), color = GameTheme.GoldBright, style = MaterialTheme.typography.titleLarge)
                TextButton({ run { SkinStudio.rollback(context) } }, enabled = library.canUndo && !busy) { Text(stringResource(R.string.skin_undo)) }
                TextButton(onClose) { Text(stringResource(R.string.common_close)) }
            }
            if (busy) LinearProgressIndicator(Modifier.fillMaxWidth())
            if (status.isNotEmpty()) Text(status, Modifier.clickable { status = "" }, color = GameTheme.InkLight, maxLines = 2, overflow = TextOverflow.Ellipsis)
            if (wide) {
                Row(Modifier.fillMaxSize(), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                    preview(Modifier.weight(0.43f))
                    content(Modifier.weight(0.57f))
                }
            } else {
                if (tab == 0) preview(Modifier.fillMaxWidth().heightIn(max = 210.dp))
                content(Modifier.weight(1f))
            }
        }
        edit?.let { screen -> StudioEditor(screen) { edit = null } }
    }
}

@Composable
private fun PresetManager(
    profile: JSONObject,
    library: StudioLibrary,
    presets: List<JSONObject>,
    packs: List<JSONObject>,
    run: StudioAction,
    apply: (JSONObject) -> Unit,
) {
    val context = LocalContext.current
    var name by rememberSaveable { mutableStateOf("") }
    var include by rememberSaveable { mutableStateOf(false) }
    var selected by remember { mutableStateOf(skinSlots) }
    var scopeExpanded by rememberSaveable { mutableStateOf(false) }
    val title = name.ifBlank { stringResource(R.string.skin_draft) }
    val scope = rememberCoroutineScope()
    val componentIndex = remember(packs) { skinComponentCatalog(packs) }
    val exporter = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("application/zip")) { uri ->
        if (uri != null) run {
            val snapshot = skinPreset(title, SkinStudio.snapshot(context))
            requireNotNull(context.contentResolver.openOutputStream(uri)).use { SkinStudio.export(context, it, snapshot, include) }
        }
    }
    val installed = SkinStudio.active(context).skinItems("catalog").map { it.getString("id") }.toSet()
    (library.presets + presets.map { "" to it }).forEach { (id, preset) ->
        val source = preset.getJSONObject("profile")
        GameSectionCard(preset.optString("name", id)) {
            SkinPreviewStrip(profilePreviewItems(source, componentIndex))
            val missing = referencedPacks(source) - installed
            if (missing.isNotEmpty()) Text("${stringResource(R.string.skin_missing)}: ${missing.joinToString()}", color = GameTheme.GoldBright)
            Row {
                TextButton({ apply(applySkinScope(profile, source, selected)) }, enabled = selected.isNotEmpty()) {
                    Text("${stringResource(R.string.skin_load)} · ${selected.size}")
                }
                if (id.isNotBlank()) TextButton({ run { SkinStudio.removePreset(context, id) } }) { Text(stringResource(R.string.skin_remove)) }
            }
        }
    }
    GameSectionCard(
        stringResource(R.string.skin_scope),
        trailing = {
            TextButton({ scopeExpanded = !scopeExpanded }) {
                Text("${selected.size}/${skinSlots.size}  ${if (scopeExpanded) "−" else "+"}")
            }
        },
    ) {
        if (scopeExpanded) {
            val groups = stringArrayResource(R.array.skin_groups)
            val labels = stringArrayResource(R.array.skin_slots)
            var detail by remember { mutableIntStateOf(-1) }
            Row {
                TextButton({ selected = skinSlots }) { Text(stringResource(R.string.skin_all)) }
                TextButton({ selected = emptySet() }) { Text(stringResource(R.string.skin_clear)) }
            }
            skinGroups.forEachIndexed { i, group ->
                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    val all = selected.containsAll(group)
                    Checkbox(all, { selected = if (all) selected - group.toSet() else selected + group })
                    TextButton({ detail = if (detail == i) -1 else i }) {
                        Text("${groups[i]}  ${group.count { it in selected }}/${group.size}  ${if (detail == i) "−" else "+"}")
                    }
                }
                if (detail == i) group.forEach { slot ->
                    Row(Modifier.padding(start = 24.dp), verticalAlignment = Alignment.CenterVertically) {
                        Checkbox(slot in selected, { selected = if (it) selected + slot else selected - slot })
                        Text(labels[skinSlots.indexOf(slot)], color = GameTheme.InkLight)
                    }
                }
            }
        }
    }
    GameSectionCard(stringResource(R.string.skin_draft)) {
        TextField(
            value = name,
            onValueChange = { name = it.take(80) },
            modifier = Modifier.fillMaxWidth(),
            singleLine = true,
            shape = RoundedCornerShape(12.dp),
            placeholder = { Text(stringResource(R.string.skin_name), color = GameTheme.InkMuted) },
            colors = TextFieldDefaults.colors(
                focusedContainerColor = Color(0xFF13192E),
                unfocusedContainerColor = Color(0xFF13192E),
                focusedTextColor = GameTheme.InkLight,
                unfocusedTextColor = GameTheme.InkLight,
                cursorColor = GameTheme.GoldBright,
                focusedIndicatorColor = Color.Transparent,
                unfocusedIndicatorColor = Color.Transparent,
                disabledIndicatorColor = Color.Transparent,
            ),
        )
        GameGlassButton(stringResource(R.string.skin_save), { run { SkinStudio.save(context, title, SkinStudio.snapshot(context)) } }, Modifier.fillMaxWidth())
        Row(verticalAlignment = Alignment.CenterVertically) {
            Checkbox(include, { include = it })
            Text(stringResource(R.string.skin_assets), color = GameTheme.InkMuted, style = MaterialTheme.typography.bodySmall)
        }
        Row {
            TextButton({ exporter.launch("SkinStudio.rbpreset.zip") }) { Text(stringResource(R.string.skin_export)) }
            TextButton({
                run {
                    val file = File(context.cacheDir, "reports/SkinStudio.rbpreset.zip")
                    file.parentFile!!.mkdirs()
                    val preset = skinPreset(title, SkinStudio.snapshot(context))
                    file.outputStream().use { SkinStudio.export(context, it, preset, include) }
                    val uri = FileProvider.getUriForFile(context, context.packageName + ".reports", file)
                    val share = Intent(Intent.ACTION_SEND).setType("application/zip").putExtra(Intent.EXTRA_STREAM, uri)
                        .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
                    scope.launch { context.startActivity(Intent.createChooser(share, null)) }
                }
            }) { Text(stringResource(R.string.skin_share)) }
        }
    }
}

@Composable
private fun LayoutPicker(profile: JSONObject, presets: List<JSONObject>, apply: (JSONObject) -> Unit, open: (String) -> Unit) {
    val screens = stringArrayResource(R.array.skin_screens)
    skinScreens.forEachIndexed { index, screen ->
        GameSectionCard(screens[index]) {
            val options = presets.mapNotNull { it.skinMap("profile").skinMap("layouts").opt(screen) as? String }.distinct()
            val current = profile.skinMap("layouts").optString(screen, "")
            SkinChoices(listOf("") + options + listOf(current), current) { ref ->
                val next = profile.skinCopy()
                val layouts = next.skinMap("layouts")
                if (ref.isEmpty()) layouts.remove(screen) else layouts.put(screen, ref)
                next.skinMap("layout_snapshots").remove(screen)
                apply(next.put("layouts", layouts))
            }
            GameGlassButton(stringResource(R.string.skin_edit), { open(screen) }, Modifier.fillMaxWidth())
        }
    }
}
