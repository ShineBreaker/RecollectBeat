use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, BTreeSet};

pub const GROUPS: [&[&str]; 8] = [
    &["note.tap", "note.top", "note.vo"],
    &[
        "note.hold",
        "note.switch_long",
        "note.slider",
        "note.slide_wide",
        "note.modifiers",
    ],
    &["stage.judge_line", "stage.top_rings", "stage.guides"],
    &["stage.backdrop", "stage.panel", "stage.frame"],
    &["fx.judgement_caption"],
    &[
        "fx.hit",
        "fx.keep",
        "fx.slide_hit",
        "fx.miss_damage",
        "fx.reflec_flight",
        "fx.milestone",
    ],
    &[
        "audio.hit_tap",
        "audio.hit_special",
        "audio.voice_cues",
        "audio.ui",
    ],
    &["hud.style", "ui.chrome", "hud.layout"],
];
pub(crate) const SCREENS: [&str; 4] = ["gameplay", "select", "ready", "result"];
pub(crate) type Dict = Map<String, Value>;
pub(crate) type Keys = BTreeMap<String, String>;

pub fn check_id(id: &str) -> Result<(), String> {
    if !(1..=128).contains(&id.len())
        || id.starts_with('.')
        || !id
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"-_ .".contains(&c))
        || id.trim() != id
        || id.ends_with('.')
    {
        return Err(format!("invalid identifier: {id:?}"));
    }
    Ok(())
}

/// Canonical ZIP paths are relative, never URLs, Windows prefixes or cross-pack references.
pub fn check_path(path: &str) -> Result<(), String> {
    if path.len() > 512
        || path.contains([':', '\\', '#'])
        || path.chars().any(char::is_control)
        || path
            .split('/')
            .any(|p| matches!(p, "" | "." | "..") || p.trim() != p || p.ends_with('.'))
    {
        return Err(format!("invalid asset path: {path:?}"));
    }
    Ok(())
}

#[derive(Deserialize)]
pub(crate) struct Source {
    pub id: String,
    pub files: Vec<String>,
    pub manifest: Option<Value>,
    pub atlas: Option<Value>,
}

#[derive(Deserialize, Serialize)]
pub(crate) struct Manifest {
    pub schema_version: u32,
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub components: Vec<Component>,
    #[serde(default)]
    pub presets: Vec<Preset>,
    #[serde(flatten)]
    pub metadata: Dict,
}

#[derive(Deserialize, Serialize, Default, Clone)]
pub(crate) struct Preset {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub slots: Keys,
    #[serde(default)]
    pub layouts: Keys,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub theme: Option<String>,
    #[serde(default)]
    pub params: BTreeMap<String, Dict>,
}

#[derive(Deserialize, Serialize, Clone, Default)]
pub(crate) struct Component {
    pub id: String,
    pub slot: String,
    #[serde(default)]
    pub name: String,
    #[serde(default, skip_serializing_if = "Dict::is_empty")]
    pub sprites: Dict,
    #[serde(default, skip_serializing_if = "Dict::is_empty")]
    pub animations: Dict,
    #[serde(default, skip_serializing_if = "Dict::is_empty")]
    pub audio: Dict,
    #[serde(default, skip_serializing_if = "Keys::is_empty")]
    pub ui: Keys,
    #[serde(default, skip_serializing_if = "Dict::is_empty")]
    pub params: Dict,
    #[serde(flatten)]
    pub extra: Dict,
}

impl Component {
    pub fn new(id: &str, slot: &str) -> Self {
        Self {
            id: id.into(),
            slot: slot.into(),
            name: id.into(),
            ..Default::default()
        }
    }
}

pub(crate) struct Pack {
    pub manifest: Manifest,
    pub files: BTreeSet<String>,
}

pub(crate) fn file(files: &BTreeSet<String>, path: &str) -> Result<(), String> {
    check_path(path)?;
    if !files.contains(path) {
        return Err(format!("missing asset {path}"));
    }
    Ok(())
}

pub(crate) fn sourced(v: &mut Value, files: &BTreeSet<String>) -> Result<(), String> {
    if let Value::String(path) = v {
        *v = json!({"src":path});
    }
    let src = v["src"].as_str().ok_or("asset needs src")?;
    file(files, src)
}

fn enum_value(v: &Value, key: &str, choices: &[&str]) -> Result<(), String> {
    if let Some(value) = v.get(key) {
        if !value.as_str().is_some_and(|s| choices.contains(&s)) {
            return Err(format!("invalid {key}: {value}"));
        }
    }
    Ok(())
}

pub(crate) fn validate_sprite(v: &Value) -> Result<(), String> {
    for (field, low, high) in [
        ("logical_size", 0.01, 16384.),
        ("anchor", -4., 4.),
        ("offset", -16384., 16384.),
    ] {
        if let Some(pair) = v.get(field) {
            let pair: [f64; 2] = serde_json::from_value(pair.clone())
                .map_err(|_| format!("expected a pair for {field}"))?;
            if !pair.iter().all(|n| (low..=high).contains(n)) {
                return Err(format!("out of bounds {field}"));
            }
        }
    }
    if let Some(dpi) = v.get("dpi_scale") {
        if !dpi.as_f64().is_some_and(|n| (0.01..=64.).contains(&n)) {
            return Err("invalid dpi_scale".into());
        }
    }
    enum_value(v, "blend", &["alpha", "add", "normal"])?;
    enum_value(v, "filter", &["nearest", "linear"])?;
    enum_value(
        v,
        "proj_mode",
        &[
            "planar",
            "upright",
            "upright_text",
            "screen",
            "screen_ortho",
        ],
    )?;
    if let Some(rect) = v.get("rect") {
        let [x, y, w, h]: [u32; 4] =
            serde_json::from_value(rect.clone()).map_err(|_| "invalid source rectangle")?;
        if w == 0 || h == 0 || x.checked_add(w).is_none() || y.checked_add(h).is_none() {
            return Err("empty or overflowing source rectangle".into());
        }
    }
    Ok(())
}

pub(crate) fn sheet_bounds(sheet: &Value) -> Result<[u32; 2], String> {
    let [cols, rows]: [u32; 2] =
        serde_json::from_value(sheet["grid"].clone()).map_err(|_| "invalid grid")?;
    let [start, end]: [u32; 2] =
        serde_json::from_value(sheet["frames"].clone()).map_err(|_| "invalid frames")?;
    if !(1..=1024).contains(&cols)
        || !(1..=1024).contains(&rows)
        || start >= end
        || end > cols * rows
    {
        return Err("frame interval exceeds grid".into());
    }
    Ok([cols, rows])
}

fn validate_effect(effect: &mut Value, files: &BTreeSet<String>) -> Result<(), String> {
    validate_sprite(effect)?;
    if let Some(fps) = effect.get("fps") {
        if !fps.as_f64().is_some_and(|v| (0.1..=480.).contains(&v)) {
            return Err("invalid effect fps".into());
        }
    }
    match effect["engine"].as_str() {
        Some("spritesheet") => {
            if let Some(sides) = effect.get_mut("per_side") {
                let sides = sides.as_object_mut().ok_or("expected per_side object")?;
                if sides.is_empty() {
                    return Err("empty per_side".into());
                }
                for (side, sheet) in sides {
                    if !matches!(side.as_str(), "local" | "opponent") {
                        return Err(format!("unknown side {side}"));
                    }
                    sourced(sheet, files)?;
                    sheet_bounds(sheet)?;
                    validate_sprite(sheet)?;
                }
            } else {
                sourced(effect, files)?;
                sheet_bounds(effect)?;
            }
        }
        Some("afp") => validate_anim(effect, files)?,
        Some("builtin" | "none") => {}
        _ => return Err("invalid effect engine".into()),
    }
    Ok(())
}

fn validate_anim(clip: &Value, files: &BTreeSet<String>) -> Result<(), String> {
    let archive = clip["archive"].as_str().ok_or("missing archive")?;
    check_id(archive)?;
    check_id(clip["scene"].as_str().ok_or("missing scene")?)?;
    file(files, &format!("anim/{archive}.anim.json"))
}

fn validate_component(c: &mut Component, files: &BTreeSet<String>) -> Result<(), String> {
    check_id(&c.id)?;
    if !GROUPS.iter().any(|g| g.contains(&c.slot.as_str())) {
        return Err(format!("unsupported slot {}", c.slot));
    }
    if c.name.is_empty() {
        c.name.clone_from(&c.id);
    }
    for (role, sprite) in &mut c.sprites {
        check_id(role)?;
        sourced(sprite, files)?;
        validate_sprite(sprite)?;
    }
    for (role, clip) in &c.animations {
        check_id(role)?;
        validate_anim(clip, files)?;
    }
    for (key, sound) in &mut c.audio {
        check_id(key)?;
        sourced(sound, files)?;
        enum_value(sound, "align", &["immediate", "end_at_song_start"])?;
        if sound
            .get("gain")
            .is_some_and(|g| !g.as_f64().is_some_and(|n| (0.0..=4.0).contains(&n)))
        {
            return Err("invalid gain".into());
        }
        if sound
            .get("offset_ms")
            .is_some_and(|g| !g.as_i64().is_some_and(|n| (-60_000..=60_000).contains(&n)))
        {
            return Err("invalid offset_ms".into());
        }
    }
    for (key, path) in &c.ui {
        check_id(key)?;
        file(files, path)?;
    }
    if let Some(effect) = c.extra.get_mut("effect") {
        validate_effect(effect, files)?;
    }
    if let Some(bg) = c.extra.get_mut("backdrop") {
        if bg["engine"] == "layered_image" {
            for field in ["normal", "clear", "clear_overlay"] {
                if let Some(value) = bg.get(field) {
                    file(
                        files,
                        value
                            .as_str()
                            .or_else(|| value["src"].as_str())
                            .ok_or("invalid backdrop layer")?,
                    )?;
                } else if field == "normal" {
                    return Err("missing normal backdrop".into());
                }
            }
        }
    }
    Ok(())
}

pub(crate) fn qualify(pack: &str, s: &str) -> String {
    if let Some(local) = s.strip_prefix("@self#") {
        format!("{pack}#{local}")
    } else if s.contains('#') {
        s.to_owned()
    } else {
        format!("{pack}#{s}")
    }
}

impl Pack {
    pub fn read(source: Source, warnings: &mut Vec<String>) -> Result<Self, String> {
        let Source {
            id,
            files,
            manifest,
            atlas,
        } = source;
        check_id(&id)?;
        if id == "builtin" || files.len() > 16384 {
            return Err("reserved pack ID or too many files".into());
        }
        let mut paths = BTreeSet::new();
        for path in &files {
            check_path(path)?;
            if !paths.insert(path.to_lowercase()) {
                return Err(format!("duplicate asset {path}"));
            }
        }
        let files = files.into_iter().collect();
        let mut m: Manifest = match manifest {
            Some(m) => serde_json::from_value(m).map_err(|e| e.to_string())?,
            None => crate::legacy::adapt(&id, &files, atlas.as_ref())?,
        };
        if m.id != id || m.schema_version != 2 || m.components.len() > 2048 || m.presets.len() > 512
        {
            return Err("invalid manifest id, version or size".into());
        }
        if m.name.is_empty() {
            m.name.clone_from(&id);
        }
        let mut ids = BTreeSet::new();
        for c in &mut m.components {
            if !ids.insert(c.id.clone()) {
                return Err(format!("duplicate component {}", c.id));
            }
            validate_component(c, &files).map_err(|e| format!("{}: {e}", c.id))?;
        }
        if m.presets.is_empty() {
            m.presets.push(Preset {
                id: "default".into(),
                name: m.name.clone(),
                ..Default::default()
            });
            for c in &m.components {
                m.presets[0]
                    .slots
                    .entry(c.slot.clone())
                    .or_insert_with(|| qualify(&id, &c.id));
            }
        }
        ids.clear();
        for preset in &mut m.presets {
            check_id(&preset.id)?;
            if !ids.insert(preset.id.clone()) {
                return Err(format!("duplicate preset {}", preset.id));
            }
            if preset.name.is_empty() {
                preset.name.clone_from(&preset.id);
            }
            for r in preset.slots.values_mut() {
                *r = qualify(&id, r);
            }
            for r in preset.layouts.values_mut().chain(preset.theme.iter_mut()) {
                *r = qualify(&id, r);
                let (p, path) = r.split_once('#').ok_or("invalid reference")?;
                check_id(p)?;
                check_path(path)?;
                if p == id {
                    file(&files, path)?;
                }
            }
        }
        for k in m.metadata.keys() {
            if !matches!(
                k.as_str(),
                "author"
                    | "version"
                    | "description"
                    | "license"
                    | "min_engine_version"
                    | "preview"
                    | "legacy"
            ) {
                warnings.push(format!("{id}: unknown metadata {k}"));
            }
        }
        Ok(Self { manifest: m, files })
    }
}
