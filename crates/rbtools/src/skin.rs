//! Inspect a skin without installing it. A folder, not a zip, is accepted intentionally:
//! authors can validate individual edits without rewriting a large archive.
use serde_json::{json, Value};
use std::fs;
use std::path::Path;

fn inventory(dir: &Path, prefix: &str, files: &mut Vec<String>) -> Result<(), String> {
    if prefix.len() > 512 {
        return Err("directory depth exceeded".into());
    }
    for item in fs::read_dir(dir).map_err(|e| e.to_string())? {
        let entry = item.map_err(|e| e.to_string())?;
        let name = entry
            .file_name()
            .into_string()
            .map_err(|_| "non-UTF8 path")?;
        let relative = format!("{prefix}{name}");
        rbskin::check_path(&relative)?;
        let ty = entry.file_type().map_err(|e| e.to_string())?;
        if ty.is_dir() {
            inventory(&entry.path(), &format!("{relative}/"), files)?;
        } else if ty.is_file() {
            files.push(relative);
        } else {
            return Err(format!("not a regular file: {relative}"));
        }
        if files.len() > 16384 {
            return Err("too many assets".into());
        }
    }
    Ok(())
}

fn metadata(root: &Path, name: &str) -> Result<Option<Value>, String> {
    let path = root.join(name);
    if !path.exists() {
        return Ok(None);
    }
    if path.metadata().map_err(|e| e.to_string())?.len() > 16 * 1024 * 1024 {
        return Err(format!("{name} too large"));
    }
    let bytes = fs::read(path).map_err(|e| e.to_string())?;
    serde_json::from_slice(&bytes)
        .map(Some)
        .map_err(|e| format!("{name}: {e}"))
}

pub fn run(root: &Path, inspect: bool) -> Result<(), String> {
    let mut files = Vec::new();
    inventory(root, "", &mut files)?;
    files.sort();
    let manifest = metadata(root, "skin.json")?;
    let atlas = metadata(root, "atlas.json")?;
    let id = manifest
        .as_ref()
        .and_then(|v| v["id"].as_str())
        .unwrap_or("legacy");
    let source = json!({"id":id,"files":files,"manifest":manifest,"atlas":atlas});
    let resolve = |profile: Value| -> Result<Value, String> {
        let request = json!({"packs":[source],"profile":profile});
        let result = rbskin::resolve_json(&request.to_string())?;
        let plan: Value = serde_json::from_str(&result).map_err(|e| e.to_string())?;
        if plan["catalog"][0].is_null() {
            return Err(plan["warnings"].to_string());
        }
        Ok(plan)
    };
    let plan = resolve(json!({"base":id}))?;
    if inspect {
        println!(
            "{}",
            serde_json::to_string_pretty(&plan).map_err(|e| e.to_string())?
        );
        return Ok(());
    }
    let pack = &plan["catalog"][0];
    let mut tested = 0;
    for preset in pack["presets"].as_array().ok_or("missing presets")? {
        let selected = resolve(preset.clone())?;
        if selected["warnings"]
            .as_array()
            .is_some_and(|warnings| !warnings.is_empty())
        {
            return Err(selected["warnings"].to_string());
        }
        rbskin::compile_atlas(&selected.to_string(), 4096, |_, path| {
            let file = root.join(path);
            if file.metadata().map_err(|e| e.to_string())?.len() > 64 * 1024 * 1024 {
                return Err("asset too large".into());
            }
            fs::read(file).map_err(|e| e.to_string())
        })?;
        tested += 1;
    }
    println!("{id}: OK ({tested} presets, {} files)", files.len());
    Ok(())
}
