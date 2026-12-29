//! Select only the clips owned by the active component. Different packs can ship the
//! same archive name, so neither the path nor the decoded texture cache may be global.
use rbrender::animation::{
    compile_archive, compile_archive_with_bindings, CompiledArchive, Role, BINDINGS,
};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Default)]
pub(super) struct Selection {
    pub pack: String,
    pub archive: String,
    scenes: BTreeMap<Role, String>,
}

impl Selection {
    pub fn compile(&self, json: &str) -> Result<CompiledArchive, String> {
        if self.pack.is_empty() {
            return compile_archive(json, &self.archive);
        }
        let bindings: Vec<_> = self
            .scenes
            .iter()
            .map(|(role, name)| (*role, name.as_str()))
            .collect();
        let mut compiled = compile_archive_with_bindings(json, &self.archive, &bindings)?;
        if !self.scenes.keys().any(|r| r.slot() == "hud.style") {
            compiled.hud_swing = None;
            compiled.hard_bar_swing = None;
            compiled.hard_hud_swing = None;
        }
        Ok(compiled)
    }

    pub fn textures(&self) -> String {
        if self.pack.is_empty() {
            format!("anim/textures/{}", self.archive)
        } else {
            format!("anim/{}/textures/{}", self.pack, self.archive)
        }
    }
}

type Groups = BTreeMap<(String, String), Selection>;
fn group<'a>(
    groups: &'a mut Groups,
    pack: &str,
    archive: &str,
) -> Result<&'a mut Selection, String> {
    rbskin::check_id(pack)?;
    rbskin::check_id(archive)?;
    Ok(groups
        .entry((pack.into(), archive.into()))
        .or_insert_with(|| Selection {
            pack: pack.into(),
            archive: archive.into(),
            ..Default::default()
        }))
}

fn choose(plan: &Value) -> Result<Vec<Selection>, String> {
    let mut groups = Groups::new();
    for (slot, c) in plan["components"]
        .as_object()
        .ok_or("invalid resolved components")?
    {
        let pack = c["pack"].as_str().ok_or("missing pack name")?;
        for field in ["legacy_archive", "legacy_music", "legacy_result"] {
            if let Some(archive) = c[field].as_str() {
                let selected = group(&mut groups, pack, archive)?;
                for (role, scene) in Role::legacy_bindings(archive) {
                    if role.slot() == slot {
                        selected.scenes.insert(role, scene.into());
                    }
                }
            }
        }
    }
    if let Some(clips) = plan["animations"].as_object() {
        for (key, clip) in clips {
            let role = Role::named(key).ok_or_else(|| format!("unknown scene role {key}"))?;
            let scene = clip["scene"].as_str().ok_or("missing scene name")?;
            let archive = clip["archive"].as_str().ok_or("missing archive name")?;
            let pack = clip["pack"].as_str().ok_or("missing pack name")?;
            for previous in groups.values_mut() {
                previous.scenes.remove(&role);
            }
            group(&mut groups, pack, archive)?
                .scenes
                .insert(role, scene.into());
        }
    }
    Ok(groups.into_values().collect())
}

pub(super) fn selected(directory: &Path) -> Result<Vec<Selection>, String> {
    let file = directory
        .parent()
        .ok_or("invalid animation directory")?
        .join("resolved.json");
    if directory.file_name().is_some_and(|s| s == "anim") && file.is_file() {
        let bytes = std::fs::read(file).map_err(|e| e.to_string())?;
        let plan = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
        return choose(&plan);
    }
    let names: std::collections::BTreeSet<_> = BINDINGS.iter().map(|(_, name, _)| *name).collect();
    Ok(names
        .into_iter()
        .map(|name| Selection {
            archive: name.into(),
            ..Default::default()
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn same_archive_name_never_leaks_into_another_slot() {
        let selected=choose(&json!({"components":{"hud.style":{"pack":"a","legacy_archive":"gmparts"},"fx.judgement_caption":{"pack":"b","legacy_archive":"gmparts"}},"animations":{"JudgeGreat":{"pack":"c","archive":"rain","scene":"flare"}}})).unwrap();
        assert_eq!(selected.len(), 3);
        assert!(selected[0].scenes.contains_key(&Role::ClearGauge));
        assert!(!selected[0].scenes.contains_key(&Role::JudgeJust));
        assert_eq!(selected[1].textures(), "anim/b/textures/gmparts");
        assert!(!selected[1].scenes.contains_key(&Role::JudgeGreat));
        assert_eq!(selected[2].scenes[&Role::JudgeGreat], "flare");
    }
}
