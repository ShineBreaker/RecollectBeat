//! Turn a legacy file inventory into selectable components without modifying its files.
use crate::catalog::{Component, Manifest};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

fn slot(name: &str) -> &'static str {
    match name {
        n if n.starts_with("judge_line")
            || n.starts_with("judge_bg")
            || n.starts_with("line_normal") =>
        {
            "stage.judge_line"
        }
        n if n.starts_with("line_top") || n.starts_with("sub_ring") => "stage.top_rings",
        n if n.starts_with("top_assist") || n == "sub_line" => "stage.guides",
        n if n.starts_with("bg_") => "stage.backdrop",
        n if n.starts_with("judge_") => "fx.judgement_caption",
        n if n.starts_with("hit_") => "fx.hit",
        n if n.starts_with("hold_loop") => "fx.keep",
        n if n.starts_with("slide_burst") => "fx.slide_hit",
        n if n.starts_with("miss_") || n.starts_with("damage_") => "fx.miss_damage",
        n if n.starts_with("eff_just_") || n.starts_with("ef_jr_") || n.starts_with("eff_loop") => {
            "fx.reflec_flight"
        }
        n if [
            "danger", "full", "exc_", "ef_tone", "onpu_", "ready_", "eff_line",
        ]
        .iter()
        .any(|prefix| n.starts_with(prefix)) =>
        {
            "fx.milestone"
        }
        n if [
            "score_",
            "combo_",
            "hud_",
            "life_",
            "jr_gauge",
            "cl_gauge",
            "reflesia_",
        ]
        .iter()
        .any(|prefix| n.starts_with(prefix)) =>
        {
            "hud.style"
        }
        n if n.starts_with("slider_") => "note.slider",
        n if n.starts_with("switch_") || n.starts_with("swich_") || n.ends_with("_switch") => {
            "note.switch_long"
        }
        n if n.starts_with("long_") || n.starts_with("hold_tail") => "note.hold",
        n if n.starts_with("vo_") => "note.vo",
        n if n.starts_with("wide_")
            || n.starts_with("obj_bigbang")
            || n.starts_with("eff_bt_")
            || n == "slide_sparks" =>
        {
            "note.slide_wide"
        }
        n if n.starts_with("top_") || n.starts_with("obj_top") => "note.top",
        n if [
            "chain_",
            "eff_chain",
            "douji_",
            "eff_douji",
            "collection_",
            "ef_jc_",
        ]
        .iter()
        .any(|prefix| n.starts_with(prefix)) =>
        {
            "note.modifiers"
        }
        _ => "note.tap",
    }
}

type Parts = BTreeMap<String, Component>;
fn part<'a>(parts: &'a mut Parts, key: &str, slot: &str) -> &'a mut Component {
    parts
        .entry(key.into())
        .or_insert_with(|| Component::new(key, slot))
}

fn atlas(parts: &mut Parts, atlas: &Value) -> Result<(), String> {
    let sprites = atlas["sprites"].as_object().ok_or("invalid legacy atlas")?;
    let width = atlas["atlas"]["width"]
        .as_u64()
        .ok_or("missing atlas width")?;
    let height = atlas["atlas"]["height"]
        .as_u64()
        .ok_or("missing atlas height")?;
    let mut names: BTreeMap<&str, &str> = BTreeMap::new();
    let mut bound = BTreeSet::new();
    if let Some(roles) = atlas["roles"].as_object() {
        for (role, target) in roles {
            let target = target.as_str().ok_or("invalid role target")?;
            if !sprites.contains_key(target) {
                return Err(format!("missing role target {target}"));
            }
            bound.insert(target);
            names.insert(role, target);
        }
    }
    for key in sprites.keys() {
        if !bound.contains(key.as_str()) {
            names.entry(key).or_insert(key);
        }
    }
    for (role, target) in names {
        let source = &sprites[target];
        let [x, y, w, h]: [u32; 4] =
            serde_json::from_value(json!([source["x"], source["y"], source["w"], source["h"]]))
                .map_err(|_| format!("bad rect {target}"))?;
        if u64::from(x) + u64::from(w) > width
            || u64::from(y) + u64::from(h) > height
            || w == 0
            || h == 0
        {
            return Err(format!("sprite outside legacy atlas: {target}"));
        }
        let slot = slot(role);
        part(parts, slot, slot).sprites.insert(
            role.into(),
            json!({"src":"atlas.png","rect":[x,y,w,h],"source_size":[width,height]}),
        );
    }
    Ok(())
}

// Archive scopes allow old movies to be filtered by slot. Unbound helpers are never drawn.
fn archive(parts: &mut Parts, name: &str) {
    let mut add = |id: &str, slot: &str| {
        part(parts, id, slot)
            .extra
            .insert("legacy_archive".into(), json!(name));
    };
    match name {
        n if n.starts_with("gmbg_") => add(n, "stage.backdrop"),
        n if n.starts_with("gmframe_") => add(n, "stage.frame"),
        "gmexp_effect" => {
            for s in ["fx.keep", "fx.miss_damage", "fx.milestone"] {
                add(s, s)
            }
        }
        n if n.starts_with("gmexp_") => {
            for s in ["fx.hit", "fx.slide_hit"] {
                add(&format!("{s}-{n}"), s)
            }
        }
        "gmobject" => {
            for s in [
                "note.switch_long",
                "note.hold",
                "note.slide_wide",
                "note.modifiers",
                "fx.reflec_flight",
                "stage.guides",
            ] {
                add(s, s)
            }
        }
        "gmparts" => {
            for s in ["fx.judgement_caption", "stage.top_rings", "hud.style"] {
                add(s, s)
            }
            // Some slots span two archives. The supplemental scenes are explicit so both
            // hosts include their textures even when the primary archive is absent.
            for (slot, role, scene) in [
                ("fx.milestone", "Ready", "ready"),
                ("fx.milestone", "Danger", "danger"),
                ("fx.milestone", "DangerEff", "danger_eff"),
                ("fx.milestone", "FailedShutter", "shutter"),
                ("fx.reflec_flight", "WallRed", "exp_kabe_red"),
                ("fx.reflec_flight", "WallBlue", "exp_kabe_blue"),
                ("fx.miss_damage", "StageDamageRed", "exp_damage_red"),
                ("fx.miss_damage", "StageDamageBlue", "exp_damage_blue"),
                ("fx.miss_damage", "DamageLowerRed", "damage_eff_you"),
                ("fx.miss_damage", "DamageLowerBlue", "damage_eff_you"),
                ("fx.miss_damage", "DamageUpperRed", "damage_eff_rival"),
                ("fx.miss_damage", "DamageUpperBlue", "damage_eff_rival"),
            ] {
                part(parts, slot, slot).animations.insert(
                    role.into(),
                    json!({"archive":name,"scene":scene,"optional":true}),
                );
            }
        }
        "music" | "result" => {
            part(parts, "ui.chrome", "ui.chrome")
                .extra
                .insert(format!("legacy_{name}"), json!(name));
        }
        _ => {}
    }
}

pub(crate) fn adapt(
    id: &str,
    files: &BTreeSet<String>,
    meta: Option<&Value>,
) -> Result<Manifest, String> {
    let mut parts = Parts::new();
    if files.contains("atlas.png") != files.contains("atlas.json")
        || files.contains("atlas.json") != meta.is_some()
    {
        return Err("incomplete legacy atlas".into());
    }
    if let Some(a) = meta {
        atlas(&mut parts, a)?;
    }
    for path in files {
        if let Some(name) = path
            .strip_prefix("anim/")
            .and_then(|s| s.strip_suffix(".anim.json"))
        {
            archive(&mut parts, name);
            continue;
        }
        let Some((stem, ext)) = path.rsplit_once('.') else {
            continue;
        };
        let stem = stem.strip_prefix("sfx/").unwrap_or(stem);
        let pieces: Vec<_> = stem.split('/').collect();
        let extension = ext.to_ascii_lowercase();
        if let ["ui", name] = pieces.as_slice() {
            if matches!(extension.as_str(), "png" | "jpg" | "jpeg" | "webp") {
                part(&mut parts, "ui.chrome", "ui.chrome")
                    .ui
                    .entry((*name).into())
                    .or_insert_with(|| path.clone());
                continue;
            }
        }
        if !matches!(
            extension.as_str(),
            "ogg" | "wav" | "m4a" | "aac" | "mp3" | "flac"
        ) {
            continue;
        }
        let (s, family, key) = match pieces.as_slice() {
            ["hit", fam, voice] => {
                if matches!(
                    *voice,
                    "long_on"
                        | "long_end"
                        | "long_loop"
                        | "bigbang"
                        | "bigbang_rival"
                        | "damage"
                        | "hit_correct"
                ) {
                    ("audio.hit_special", *fam, *voice)
                } else {
                    ("audio.hit_tap", *fam, *voice)
                }
            }
            ["ui", key] => {
                if matches!(*key, "decide" | "countdown" | "result_in" | "fc" | "exc") {
                    ("audio.voice_cues", "ui", *key)
                } else {
                    ("audio.ui", "ui", *key)
                }
            }
            ["hit", key] => ("audio.hit_tap", *key, "just"),
            _ => continue,
        };
        let key = match key {
            "just" => "hit_just",
            "great" => "hit_great",
            "good" => "hit_good",
            k => k,
        };
        let component = part(&mut parts, &format!("{s}-{family}"), s);
        component.name = family.into();
        component.audio.insert(key.into(), json!({"src":path}));
    }
    if parts.is_empty() {
        return Err("no recognized legacy resources".into());
    }
    Ok(Manifest {
        schema_version: 2,
        id: id.into(),
        name: id.into(),
        components: parts.into_values().collect(),
        presets: Vec::new(),
        metadata: [("legacy".into(), json!(true))].into_iter().collect(),
    })
}
