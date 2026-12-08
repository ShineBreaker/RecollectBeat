use rbafp::{bytecode, AnimPackage, IrTag, SceneInstance};
use std::{
    env, fs,
    path::{Path, PathBuf},
};

fn check_actions(tags: &[IrTag], scene: &str) -> usize {
    tags.iter()
        .map(|tag| match tag {
            IrTag::DoAction {
                bytecode_hex,
                constants,
                ..
            } => {
                bytecode::decode(bytecode_hex, constants)
                    .unwrap_or_else(|error| panic!("{scene} tag {}: {error}", tag.index()));
                1
            }
            IrTag::PlaceObject(place) => {
                for trigger in &place.triggers {
                    bytecode::decode(&trigger.bytecode_hex, &trigger.constants).unwrap_or_else(
                        |error| panic!("{scene} trigger on tag {}: {error}", tag.index()),
                    );
                }
                place.triggers.len()
            }
            IrTag::DefineSprite { tags, .. } => check_actions(tags, scene),
            _ => 0,
        })
        .sum()
}

fn check_package(path: &Path) -> (usize, usize) {
    let package = AnimPackage::parse(&fs::read_to_string(path).unwrap())
        .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    assert!(package.warnings.is_empty(), "{:?}", package.warnings);
    let mut scripts = 0;
    for scene in &package.scenes {
        let name = format!("{}/{}", package.archive, scene.name);
        scripts += check_actions(&scene.tags, &name);
        let mut instance =
            SceneInstance::new(scene).unwrap_or_else(|error| panic!("{name}: {error}"));
        for tick in 0..=scene.frames.len() {
            instance
                .step()
                .unwrap_or_else(|error| panic!("{name} tick {tick}: {error}"));
            if tick < 2 && name == "card/cmp_b" {
                let child = instance.root.placed.iter().find(|p| p.depth == 5).unwrap();
                let rbafp::eval::PlacedKind::Clip(child) = &child.kind else {
                    panic!("{name}: missing movie")
                };
                assert_eq!(child.frame, 71 + tick as u32);
                assert_eq!(child.integer_members.get("frameOffset"), Some(&70));
            }
        }
    }
    (package.scenes.len(), scripts)
}

/// Count display-list placements that instantiate `tag_id` anywhere in a scene tree.
fn count_placements(tags: &[IrTag], tag_id: u16) -> usize {
    tags.iter()
        .map(|tag| match tag {
            IrTag::DefineSprite { tags, .. } => count_placements(tags, tag_id),
            IrTag::PlaceObject(place) => usize::from(place.source_tag_id == Some(tag_id)),
            _ => 0,
        })
        .sum()
}

#[test]
fn installed_gameplay_timelines() {
    let Some(path) = env::var_os("RB_ANIM_DIR").map(PathBuf::from) else {
        return;
    };
    let mut scenes = 0;
    let mut scripts = 0;
    for stem in [
        "gmbg_00",
        "gmbg_01",
        "gmbg_02",
        "gmexp_00",
        "gmexp_effect",
        "gmframe_00",
        "gmframe_01",
        "gmframe_02",
        "gmframe_03",
        "gmframe_04",
        "gmframe_05",
        "gmobject",
        "gmparts",
        "gmvs",
    ] {
        let (s, a) = check_package(&path.join(format!("{stem}.anim.json")));
        scenes += s;
        scripts += a;
    }
    assert_eq!((scenes, scripts), (136, 1793));
    let alternate = path.join("gmexp_01.anim.json");
    if alternate.is_file() {
        assert_eq!(check_package(&alternate), (4, 119));
    }
}

#[test]
fn installed_full_timelines() {
    let Some(root) = env::var_os("RB_FULL_ANIM_DIR") else {
        return;
    };
    let (mut packages, mut scenes, mut scripts) = (0, 0, 0);
    let (mut mask_scenes, mut mask_placements) = (0, 0);
    for entry in fs::read_dir(root).unwrap() {
        let path = entry.unwrap().path();
        if path
            .file_name()
            .unwrap()
            .to_string_lossy()
            .ends_with(".anim.json")
        {
            let package = AnimPackage::parse(&fs::read_to_string(&path).unwrap()).unwrap();
            for scene in &package.scenes {
                if let Some(&tag_id) = scene.exported_tags.get("aep_mask_dummy") {
                    mask_scenes += 1;
                    mask_placements += count_placements(&scene.tags, tag_id);
                }
            }
            let (s, a) = check_package(&path);
            packages += 1;
            scenes += s;
            scripts += a;
        }
    }
    assert_eq!((packages, scenes, scripts), (60, 652, 5265));
    // The engine exports aep_mask_dummy in every shipped scene. It is a built-in
    // placeholder, not art: no display list instantiates it, and the 16x16
    // magenta shape inside eff_just_head_*_01 is only reachable through sprites
    // that the root never places. Drawing only placed leaves is therefore the
    // correct ordinary-mode behavior.
    assert_eq!((mask_scenes, mask_placements), (652, 0));
}
