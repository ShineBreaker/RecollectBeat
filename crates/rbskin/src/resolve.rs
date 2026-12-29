use crate::catalog::{
    check_id, file, Component, Dict, Keys, Pack, Preset, Source, GROUPS, SCREENS,
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default, Deserialize)]
#[serde(default)]
struct Profile {
    base: String,
    preset: String,
    slots: Keys,
    layouts: Keys,
    theme: Option<String>,
    params: BTreeMap<String, Dict>,
}
#[derive(Deserialize)]
struct Input {
    packs: Vec<Source>,
    #[serde(default)]
    profile: Profile,
}

type Library = BTreeMap<String, Pack>;

fn find_preset<'a>(library: &'a Library, r: &str) -> Option<&'a Preset> {
    let (id, preset) = r.split_once('#').unwrap_or((r, ""));
    let presets = &library.get(id)?.manifest.presets;
    if preset.is_empty() {
        presets.first()
    } else {
        presets.iter().find(|p| p.id == preset)
    }
}

fn resolve_path(library: &Library, r: &str) -> Result<(), String> {
    let (id, path) = r.split_once('#').ok_or("expected pack#path")?;
    if id == "builtin" {
        return check_id(path);
    }
    let pack = library
        .get(id)
        .ok_or_else(|| format!("missing pack {id}"))?;
    file(&pack.files, path)
}

fn component(library: &Library, slot: &str, r: &str) -> Result<Option<Component>, String> {
    let (id, key) = r.split_once('#').ok_or("expected pack#component")?;
    if id == "builtin" {
        return match key {
            "default" => Ok(None),
            "none" if slot.starts_with("fx.") || matches!(slot, "stage.guides" | "stage.frame") => {
                let mut c = Component::new("none", slot);
                c.extra.insert("effect".into(), json!({"engine":"none"}));
                Ok(Some(c))
            }
            _ => Err(format!("unknown builtin or required slot: {slot}")),
        };
    }
    let pack = library
        .get(id)
        .ok_or_else(|| format!("missing pack {id}"))?;
    pack.manifest
        .components
        .iter()
        .find(|c| c.id == key && c.slot == slot)
        .cloned()
        .map(Some)
        .ok_or_else(|| format!("{r} cannot supply {slot}"))
}

fn tagged(pack: &str, value: &Value) -> Value {
    let mut asset = if value.is_string() {
        json!({"src":value})
    } else {
        value.clone()
    };
    asset["pack"] = json!(pack);
    asset
}

#[derive(Default)]
struct Plan {
    slots: Keys,
    components: Dict,
    sprites: Dict,
    audio: Dict,
    animations: Dict,
    ui: Keys,
    warnings: Vec<String>,
}

fn select_sheet(component: &Component, side: &str) -> Result<Value, String> {
    let mut fields = component
        .extra
        .get("effect")
        .and_then(Value::as_object)
        .cloned()
        .ok_or("effect missing")?;
    if fields.get("engine").and_then(Value::as_str) != Some("spritesheet") {
        return Err("a side override needs two spritesheet components".into());
    }
    if let Some(sides) = fields.remove("per_side") {
        fields.extend(
            sides[side]
                .as_object()
                .ok_or_else(|| format!("missing {side} sheet"))?
                .clone(),
        );
    }
    Ok(Value::Object(fields))
}

impl Plan {
    fn add(&mut self, library: &Library, pack: &str, mut c: Component) -> Result<(), String> {
        if c.slot == "hud.style" {
            if let Some(style) = c.params.get("style").and_then(Value::as_str) {
                if !matches!(
                    style,
                    "modern_glass" | "arcade_bitmap" | "arcade_afp" | "minimal"
                ) {
                    return Err("invalid HUD style".into());
                }
                c.extra.insert("style".into(), json!(style));
            }
        }
        let mut opponent_pack = pack.to_owned();
        if c.slot == "fx.hit" {
            if let Some(r) = c
                .params
                .get("opponent_ref")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
            {
                let other =
                    component(library, &c.slot, r)?.ok_or("opponent requires a hit sheet")?;
                opponent_pack = r.split_once('#').ok_or("missing pack id")?.0.into();
                let local = select_sheet(&c, "local")?;
                let opponent = select_sheet(&other, "opponent")?;
                c.extra.get_mut("effect").ok_or("missing primary sheet")?["per_side"] =
                    json!({"local":local,"opponent":opponent});
            }
        }
        for (role, v) in &c.sprites {
            if self.sprites.insert(role.clone(), tagged(pack, v)).is_some() {
                return Err(format!("duplicate active role {role}"));
            }
        }
        for (key, v) in &c.audio {
            let mut cue = tagged(pack, v);
            if let Some(gain) = c.params.get("gain").and_then(Value::as_f64) {
                cue["gain"] = json!(gain.clamp(0.0, 4.0));
            }
            if let Some(offset) = c.params.get("offset_ms").and_then(Value::as_i64) {
                cue["offset_ms"] = json!(offset.clamp(-60_000, 60_000));
            }
            if let Some(align @ ("immediate" | "end_at_song_start")) =
                c.params.get("align").and_then(Value::as_str)
            {
                cue["align"] = json!(align);
            }
            self.audio.insert(key.clone(), cue);
        }
        for (key, path) in &c.ui {
            self.ui.insert(key.clone(), format!("{pack}#{path}"));
        }
        for (role, clip) in &c.animations {
            self.animations.insert(role.clone(), tagged(pack, clip));
        }
        if let Some(effect) = c.extra.get("effect") {
            match effect["engine"].as_str() {
                Some("spritesheet") => {
                    let key = c.slot.replace('.', "_");
                    if let Some(sides) = effect["per_side"].as_object() {
                        for (side, sheet) in sides {
                            let source_pack = if side == "opponent" {
                                &opponent_pack
                            } else {
                                pack
                            };
                            self.sprites
                                .insert(format!("{key}_{side}"), tagged(source_pack, sheet));
                        }
                    } else {
                        self.sprites.insert(key, tagged(pack, effect));
                    }
                }
                Some("afp") => {
                    let role = match c.slot.as_str() {
                        "fx.hit" => "Hit",
                        "fx.keep" => "Keep",
                        "fx.slide_hit" => "SlideHit",
                        "fx.miss_damage" => "Damage",
                        "fx.reflec_flight" => "ReflecFlight",
                        "fx.judgement_caption" => "JudgeJust",
                        "fx.milestone" => "Ready",
                        "stage.frame" => "Frame1",
                        "stage.backdrop" => "Background",
                        "stage.top_rings" => "TopRingGlow",
                        "stage.guides" => "TopAssistBeam",
                        _ => return Err(format!("{} requires named animations", c.slot)),
                    };
                    self.animations.insert(role.into(), tagged(pack, effect));
                }
                _ => {}
            }
        }
        if let Some(bg) = c
            .extra
            .get("backdrop")
            .filter(|bg| bg["engine"] == "layered_image")
        {
            for (field, key) in [
                ("normal", "bg_playfield"),
                ("clear", "bg_playfield_clear"),
                ("clear_overlay", "bg_clear_eff"),
            ] {
                if let Some(layer) = bg.get(field) {
                    self.sprites.insert(key.into(), tagged(pack, layer));
                }
            }
        }
        let mut v = serde_json::to_value(&c).map_err(|e| e.to_string())?;
        v["pack"] = json!(pack);
        self.components.insert(c.slot, v);
        Ok(())
    }
}

/// Resolve without touching files. Missing selections fall through independently. A profile stores
/// references, not copies of mutable pack content. Presets cannot reference other presets.
pub fn resolve_json(input: &str) -> Result<String, String> {
    if input.len() > 32 * 1024 * 1024 {
        return Err("skin catalog exceeds 32 MiB".into());
    }
    let Input { packs, profile } = serde_json::from_str(input).map_err(|e| e.to_string())?;
    let mut library = Library::new();
    let mut plan = Plan::default();
    let mut ids = BTreeSet::new();
    for source in packs {
        let id = source.id.clone();
        if !ids.insert(id.to_ascii_lowercase()) {
            return Err(format!("duplicate pack {id}"));
        }
        match Pack::read(source, &mut plan.warnings) {
            Ok(pack) => {
                library.insert(id, pack);
            }
            Err(e) => plan.warnings.push(format!("{id}: {e}")),
        }
    }
    let mut baseline = Preset::default();
    for name in [&profile.base, &profile.preset] {
        if name.is_empty() || name == "builtin" || name == "builtin#default" {
            continue;
        }
        if let Some(preset) = find_preset(&library, name) {
            baseline.slots.extend(preset.slots.clone());
            baseline.layouts.extend(preset.layouts.clone());
            if preset.theme.is_some() {
                baseline.theme.clone_from(&preset.theme);
            }
            baseline.params.extend(preset.params.clone());
        } else {
            plan.warnings.push(format!("missing preset or base {name}"));
        }
    }
    for slot in profile.slots.keys().chain(baseline.slots.keys()) {
        if !GROUPS.iter().any(|g| g.contains(&slot.as_str())) {
            plan.warnings.push(format!("unknown slot {slot}"));
        }
    }
    for &slot in GROUPS.into_iter().flatten() {
        for reference in [profile.slots.get(slot), baseline.slots.get(slot)]
            .into_iter()
            .flatten()
            .map(String::as_str)
            .chain(["builtin#default"])
        {
            match component(&library, slot, reference) {
                Ok(selection) => {
                    plan.slots.insert(slot.into(), reference.into());
                    let mut current = selection.unwrap_or_else(|| Component::new("default", slot));
                    if baseline.slots.get(slot).is_some_and(|s| s == reference) {
                        if let Some(p) = baseline.params.get(slot) {
                            current.params.extend(p.clone());
                        }
                    }
                    if let Some(p) = profile.params.get(slot) {
                        current.params.extend(p.clone());
                    }
                    if reference != "builtin#default" || !current.params.is_empty() {
                        let (pack, _) = reference
                            .split_once('#')
                            .ok_or("invalid resolved reference")?;
                        plan.add(&library, pack, current)?;
                    }
                    break;
                }
                Err(e) => plan.warnings.push(format!("{slot}: {e}")),
            }
        }
    }
    let mut path = |preferred: Option<&String>, base: Option<&String>| {
        for r in [preferred, base].into_iter().flatten() {
            match resolve_path(&library, r) {
                Ok(()) => return Some(r.clone()),
                Err(e) => plan.warnings.push(format!("{r}: {e}")),
            }
        }
        None
    };
    let mut layouts = Keys::new();
    for screen in SCREENS {
        if let Some(r) = path(profile.layouts.get(screen), baseline.layouts.get(screen)) {
            layouts.insert(screen.into(), r);
        }
    }
    let theme = path(profile.theme.as_ref(), baseline.theme.as_ref());
    let catalog: Vec<_> = library.values().map(|p| &p.manifest).collect();
    Ok(json!({"catalog":catalog,"groups":GROUPS,"slots":plan.slots,"components":plan.components,"sprites":plan.sprites,"audio":plan.audio,"ui":plan.ui,"animations":plan.animations,"layouts":layouts,"theme":theme,"warnings":plan.warnings}).to_string())
}
