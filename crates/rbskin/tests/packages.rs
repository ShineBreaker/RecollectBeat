use rbskin::{check_path, compile_atlas, resolve_json, GROUPS};
use serde_json::{json, Value};
use std::io::Cursor;

fn resolve(input: Value) -> Value {
    serde_json::from_str(&resolve_json(&input.to_string()).unwrap()).unwrap()
}
fn image(w: u32, h: u32, rgba: &[u8]) -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut enc = png::Encoder::new(&mut bytes, w, h);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().unwrap().write_image_data(rgba).unwrap();
    bytes
}
fn demo() -> Value {
    json!({"id":"moss","files":["disc.png","line.png","layout.json","theme.json"],"manifest":{"schema_version":2,"id":"moss","components":[
        {"id":"heads","slot":"note.tap","sprites":{"tap_local":{"src":"disc.png","dpi_scale":2,"rect":[1,0,1,1]},"tap_opponent":{"src":"disc.png","rect":[0,0,1,1]}}},
        {"id":"line","slot":"stage.judge_line","sprites":{"judge_line_local":"line.png"}}
    ],"presets":[{"id":"both","slots":{"note.tap":"@self#heads","stage.judge_line":"line"},"layouts":{"result":"layout.json"},"theme":"theme.json"}]}})
}
#[test]
fn large_background_is_filtered_without_moving_its_logical_edges() {
    let source = image(512, 2, &[255, 0, 0, 255, 0, 255, 0, 0].repeat(512));
    let plan = json!({"sprites":{
        "bg_playfield":{"pack":"a","src":"sky.png","dpi_scale":2},
        "bg_playfield_clear":{"pack":"a","src":"sky.png","logical_size":[96,48]}
    }});
    let out = compile_atlas(&plan.to_string(), 300, |_, _| Ok(source.clone())).unwrap();
    let meta: Value = serde_json::from_str(&out.manifest).unwrap();
    assert_eq!(meta["atlas"]["width"], 260);
    assert_eq!(
        meta["sprites"]["bg_playfield"],
        meta["sprites"]["bg_playfield_clear"]
    );
    assert_eq!(
        meta["metrics"]["bg_playfield"]["logical_size"],
        json!([256.0, 1.0])
    );
    assert_eq!(
        meta["metrics"]["bg_playfield_clear"]["logical_size"],
        json!([96, 48])
    );
    assert_eq!(meta["warnings"].as_array().unwrap().len(), 2);
    let mut reader = png::Decoder::new(Cursor::new(out.png)).read_info().unwrap();
    let mut data = vec![0; reader.output_buffer_size().unwrap()];
    reader.next_frame(&mut data).unwrap();
    assert!(data
        .as_chunks::<4>()
        .0
        .iter()
        .all(|c| *c == [255, 0, 0, 128]));
    let digits = json!({"sprites":{"hud_digits":{"pack":"a","src":"hud.png"}}});
    assert!(compile_atlas(&digits.to_string(), 300, |_, _| Ok(source.clone())).is_err());
}

#[test]
fn split_sheets_and_cue_overrides_are_shared_between_hosts() {
    let pack = |id: &str| {
        json!({"id":id,"files":["hit.png","cue.ogg"],"manifest":{"id":id,"schema_version":2,"components":[
            {"id":"pulse","slot":"fx.hit","effect":{"engine":"spritesheet","src":"hit.png","grid":[4,2],"frames":[0,8]}},
            {"id":"voice","slot":"audio.voice_cues","audio":{"countdown":"cue.ogg"}}
        ]}})
    };
    let result = resolve(
        json!({"packs":[pack("spring"),pack("autumn")],"profile":{"base":"spring","params":{"fx.hit":{"opponent_ref":"autumn#pulse"},"audio.voice_cues":{"gain":0.6,"offset_ms":-80,"align":"end_at_song_start"},"hud.style":{"style":"arcade_bitmap"}}}}),
    );
    assert_eq!(result["sprites"]["fx_hit_local"]["pack"], "spring");
    assert_eq!(result["sprites"]["fx_hit_opponent"]["pack"], "autumn");
    assert!(result["sprites"]["fx_hit"].is_null());
    assert_eq!(result["components"]["hud.style"]["style"], "arcade_bitmap");
    assert_eq!(
        result["audio"]["countdown"],
        json!({"pack":"spring","src":"cue.ogg","offset_ms":-80,"gain":0.6,"align":"end_at_song_start"})
    );
}

#[test]
fn resolves_per_slot_overrides_and_independent_layouts() {
    let audio =
        json!({"id":"pad","files":["hit/Rain/just.ogg","hit/Rain/long_loop.ogg","ui/back.ogg"]});
    let result = resolve(
        json!({"packs":[demo(),audio],"profile":{"base":"moss","slots":{"note.tap":"moss#line","audio.hit_tap":"pad#audio.hit_tap-Rain","fx.hit":"builtin#none","stage.judge_line":"builtin#default"},"params":{"note.tap":{"scale":1.25}},"layouts":{"result":"missing#layout.json"}}}),
    );
    assert_eq!(GROUPS.len(), 8);
    assert_eq!(result["slots"].as_object().unwrap().len(), 28);
    assert_eq!(result["audio"]["hit_just"]["pack"], "pad");
    assert!(result["audio"]["long_loop"].is_null());
    assert_eq!(result["components"]["note.tap"]["params"]["scale"], 1.25);
    assert_eq!(result["sprites"]["tap_local"]["pack"], "moss");
    assert_eq!(result["components"]["fx.hit"]["effect"]["engine"], "none");
    assert!(result["sprites"]["judge_line_local"].is_null());
    assert_eq!(result["layouts"]["result"], "moss#layout.json");
    assert_eq!(result["theme"], "moss#theme.json");
    assert_eq!(result["warnings"].as_array().unwrap().len(), 2);
}
#[test]
fn only_decodes_selected_sources_once_and_extrudes_edges() {
    let result = resolve(
        json!({"packs":[demo()],"profile":{"base":"moss","slots":{"stage.judge_line":"builtin#default"}}}),
    );
    let mut requests = Vec::new();
    let compiled = compile_atlas(&result.to_string(), 16, |p, path| {
        requests.push(format!("{p}/{path}"));
        Ok(image(2, 1, &[80, 40, 0, 128, 255, 255, 0, 255]))
    })
    .unwrap();
    assert_eq!(requests, ["moss/disc.png"]);
    let manifest: Value = serde_json::from_str(&compiled.manifest).unwrap();
    assert_eq!(manifest["metrics"]["tap_local"]["dpi_scale"], 2);
    let mut reader = png::Decoder::new(Cursor::new(&compiled.png))
        .read_info()
        .unwrap();
    let mut data = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut data).unwrap();
    for (name, color) in [
        ("tap_local", [255, 255, 0, 255]),
        ("tap_opponent", [80, 40, 0, 128]),
    ] {
        let sprite = &manifest["sprites"][name];
        let (x, y) = (sprite["x"].as_u64().unwrap(), sprite["y"].as_u64().unwrap());
        for row in y - 2..=y + 2 {
            for col in x - 2..=x + 2 {
                let start = (row * info.width as u64 + col) as usize * 4;
                assert_eq!(data[start..start + 4], color);
            }
        }
    }
}
#[test]
fn invalid_assets_are_isolated_and_checked_before_publishing() {
    for path in [
        "/absolute",
        "C:/bad",
        "../bad",
        "pack#alias",
        "a/./b",
        "a//b",
        "a\\b",
        "a/..",
        "b\0",
    ] {
        assert!(check_path(path).is_err());
    }
    let mut bad = demo();
    bad["id"] = json!("broken");
    bad["manifest"]["id"] = json!("broken");
    bad["manifest"]["components"][0]["sprites"]["tap_local"]["src"] = json!("../a");
    let plan = resolve(json!({"packs":[bad,demo()],"profile":{"base":"moss"}}));
    assert_eq!(plan["catalog"].as_array().unwrap().len(), 1);
    assert_eq!(plan["warnings"].as_array().unwrap().len(), 1);
    assert!(compile_atlas(&plan.to_string(), 32, |_, _| Ok(image(1, 1, &[255; 4]))).is_err());
    assert!(compile_atlas(&plan.to_string(), 4, |_, _| Ok(image(2, 1, &[255; 8]))).is_err());
    assert!(resolve_json(&json!({"packs":[demo(),demo()]}).to_string()).is_err());
}
#[test]
fn legacy_atlas_preserves_aliases_and_splits_movies() {
    let atlas = json!({"atlas":{"width":2,"height":1},"sprites":{"custom":{"x":0,"y":0,"w":1,"h":1},"judge_just_00":{"x":1,"y":0,"w":1,"h":1}},"roles":{"tap_local":"custom"}});
    let plan = resolve(
        json!({"packs":[{"id":"winter","files":["atlas.png","atlas.json","anim/gmparts.anim.json","anim/gmbg_24.anim.json","anim/gmframe_11.anim.json","ui/a_en.png"],"atlas":atlas}],"profile":{"base":"winter","slots":{"fx.judgement_caption":"builtin#default"}}}),
    );
    assert_eq!(plan["sprites"]["tap_local"]["rect"], json!([0, 0, 1, 1]));
    assert!(plan["sprites"]["judge_just_00"].is_null());
    assert!(plan["components"]["fx.judgement_caption"].is_null());
    assert_eq!(plan["animations"]["Ready"]["archive"], "gmparts");
    assert_eq!(plan["slots"]["stage.backdrop"], "winter#gmbg_24");
    assert_eq!(plan["slots"]["stage.frame"], "winter#gmframe_11");
    assert_eq!(plan["ui"]["a_en"], "winter#ui/a_en.png");
}
#[test]
fn metadata_only_fork_capabilities_run_through_the_real_compiler() {
    let mut source = json!({"id":"tiles","files":["a.png","b.png","c.png"],"manifest":{"id":"tiles","schema_version":2,"components":[
        {"id":"hit","slot":"fx.hit","effect":{"engine":"spritesheet","exclusive":true,"fps":60,"logical_size":[85,85],"blend":"add","per_side":{"local":{"src":"a.png","grid":[12,6],"frames":[0,24]},"opponent":{"src":"b.png","grid":[12,6],"frames":[0,24]}}}},
        {"id":"keep","slot":"fx.keep","effect":{"engine":"spritesheet","src":"a.png","grid":[12,6],"frames":[24,48]}},
        {"id":"change","slot":"stage.backdrop","backdrop":{"engine":"layered_image","normal":"b.png","clear":"c.png","clear_overlay":{"src":"a.png","blend":"add"}}},
        {"id":"caption","slot":"fx.judgement_caption","sprites":{"judge_just_00":{"src":"c.png","logical_size":[147,160]}}}
    ]}});
    let resolve_source = |s: &Value| resolve(json!({"packs":[s],"profile":{"base":"tiles"}}));
    let plan = resolve_source(&source);
    let mut count = 0;
    let compiled = compile_atlas(&plan.to_string(), 128, |_, _| {
        count += 1;
        Ok(image(12, 6, &[220; 288]))
    })
    .unwrap();
    assert_eq!(count, 3);
    let result: Value = serde_json::from_str(&compiled.manifest).unwrap();
    for role in [
        "fx_hit_local",
        "fx_hit_opponent",
        "fx_keep",
        "bg_playfield",
        "bg_playfield_clear",
        "bg_clear_eff",
    ] {
        assert!(result["roles"][role].is_string());
    }
    assert_eq!(
        result["metrics"]["judge_just_00"]["logical_size"],
        json!([147, 160])
    );
    source["manifest"]["components"][1]["effect"]["frames"] = json!([24, 73]);
    assert_eq!(resolve_source(&source)["catalog"], json!([]));
}

#[test]
fn bundled_bar_notes_pack_resolves_compiles_and_supports_partial_mixing() {
    let manifest: Value = serde_json::from_str(include_str!(
        "../../../assets/skin/packs/builtin-bar/skin.json"
    ))
    .unwrap();
    let atlas_png = include_bytes!("../../../assets/skin/packs/builtin-bar/atlas.png");
    let source = json!({
        "id": "builtin-bar",
        "files": ["atlas.png", "skin.json"],
        "manifest": manifest,
    });

    let full = resolve(json!({"packs": [source], "profile": {"preset": "builtin-bar#bar-notes"}}));
    assert_eq!(full["warnings"], json!([]));
    for slot in [
        "note.tap",
        "note.top",
        "note.vo",
        "note.hold",
        "note.switch_long",
        "note.slider",
        "note.slide_wide",
        "note.modifiers",
    ] {
        assert!(
            full["slots"][slot]
                .as_str()
                .is_some_and(|r| r.starts_with("builtin-bar#")),
            "slot {slot} should resolve to builtin-bar"
        );
    }
    assert_eq!(
        full["components"]["note.tap"]["params"]["rotate_with_angle"],
        json!(false)
    );
    assert_eq!(
        full["components"]["note.top"]["params"]["rotate_with_angle"],
        json!(false)
    );
    let compiled = compile_atlas(&full.to_string(), 4096, |pack, path| {
        assert_eq!(pack, "builtin-bar");
        assert_eq!(path, "atlas.png");
        Ok(atlas_png.to_vec())
    })
    .unwrap();
    let out: Value = serde_json::from_str(&compiled.manifest).unwrap();
    assert_eq!(out["warnings"], json!([]));
    assert_eq!(out["metrics"]["tap_local"]["dpi_scale"], json!(2));
    assert_eq!(out["metrics"]["douji_ring_classic"]["blend"], json!("add"));
    assert_eq!(out["sprites"]["tap_local"]["w"], json!(144));
    assert_eq!(out["sprites"]["tap_local"]["h"], json!(56));

    // Partial mix: bar tap notes while keeping built-in default TOP & hold notes.
    let mixed = resolve(json!({
        "packs": [source],
        "profile": {"slots": {"note.tap": "builtin-bar#tap", "note.top": "builtin#default"}}
    }));
    assert_eq!(mixed["warnings"], json!([]));
    assert_eq!(mixed["slots"]["note.tap"], json!("builtin-bar#tap"));
    assert_eq!(mixed["slots"]["note.top"], json!("builtin#default"));
    assert!(mixed["sprites"]["tap_local"].is_object());
    assert!(mixed["sprites"]["top_local"].is_null());
}
