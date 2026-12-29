use super::*;
use serde_json::json;

fn anim_dir(name: &str) -> Option<std::path::PathBuf> {
    let mut root = std::path::PathBuf::from(std::env::var_os(name)?);
    if root.is_relative() && !root.is_dir() {
        root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join(root);
    }
    Some(root)
}

#[test]
fn builtin_hud_swing_shakes_from_the_on_label_and_returns_to_rest() {
    let swing = HudSwing::builtin();
    assert_eq!(swing.len(), 32);
    // Root frames 5, 8, 15, 19, 21 and 35 of the reference timeline.
    for (tick, expected) in [
        (1, 373.65),
        (4, 344.0),
        (11, 420.0),
        (15, 385.45),
        (17, 368.0),
        (31, 381.55),
    ] {
        assert_eq!(swing.at(tick), expected, "tick {tick}");
    }
    // The `on` frame itself is still the rest pose, and so is everything after the
    // last sample: no shake and a finished shake both read as centred.
    for tick in [0, 32, 100, -1] {
        assert_eq!(swing.at(tick), 384.0, "tick {tick}");
    }
}

#[test]
fn installed_gmbase_swing_is_shared_by_all_hud_children() {
    let Some(root) = anim_dir("RB_ANIM_DIR") else {
        return;
    };
    let path = std::path::Path::new(&root).join("gmparts.anim.json");
    let package = AnimPackage::parse(&std::fs::read_to_string(path).unwrap()).unwrap();
    let scene = package.scene("gmbase_00").unwrap();
    let swing = HudSwing::compile(scene).unwrap();
    assert_eq!(swing.len(), 32);
    const HUD_MOVIES: [&str; 10] = [
        "jr_gauge_rival",
        "cl_gauge_you",
        "score_as_rival",
        "score_rival",
        "score_as_you",
        "score_you",
        "combo_as_rival",
        "combo_rival",
        "combo_as_you",
        "combo_you",
    ];
    // All children share the authored swing. The root timeline stops at frame 3
    // because of the scene's `do_action`, so the sample comes from the authored rows.
    for tick in -1..=swing.len() as i32 {
        for name in HUD_MOVIES {
            let child = HudSwing::compile_movie(scene, name)
                .unwrap_or_else(|error| panic!("{name}: {error}"));
            assert_eq!(child.at(tick), swing.at(tick), "{name} tick {tick}");
        }
        // The builtin table is the reference timeline value for value.
        assert_eq!(swing.at(tick), HudSwing::builtin().at(tick), "tick {tick}");
    }
}

#[test]
fn hard_bar_swing_rides_its_own_curve() {
    let body = HudSwing::builtin_hard();
    let bar = HudSwing::builtin_hard_bar();
    // Root frames 5, 6 and 7: the bar starts 0.35/0.65/0.95 px right of the body.
    assert_eq!((body.at(1), bar.at(1)), (373.65, 374.0));
    assert_eq!((body.at(2), bar.at(2)), (363.35, 364.0));
    assert_eq!((body.at(3), bar.at(3)), (353.05, 354.0));
    // From root frame 16 the bar decays on its own and ends at 381.75, not 381.55.
    assert_eq!((body.at(12), bar.at(12)), (411.65, 411.3));
    assert_eq!((body.at(18), bar.at(18)), (372.5, 373.0));
    assert_eq!((body.at(31), bar.at(31)), (381.55, 381.75));
    // Where the two curves meet, and after the swing.
    for tick in [0, 4, 8, 11, 32, 60] {
        assert_eq!(body.at(tick), bar.at(tick), "tick {tick}");
    }
}

#[test]
fn installed_gmbase_01_swings_come_from_its_own_children() {
    let Some(root) = anim_dir("RB_ANIM_DIR") else {
        return;
    };
    let path = std::path::Path::new(&root).join("gmparts.anim.json");
    let package = AnimPackage::parse(&std::fs::read_to_string(path).unwrap()).unwrap();
    let scene = package.scene("gmbase_01").unwrap();
    let body = HudSwing::compile_movie(scene, HudSwing::HARD_MOVIE).unwrap();
    let bar = HudSwing::compile_movie(scene, HudSwing::HARD_BAR_MOVIE).unwrap();
    assert_eq!((body.len(), bar.len()), (32, 32));
    // Both builtin tables are the authored timelines value for value.
    for tick in -1..=body.len() as i32 {
        assert_eq!(
            body.at(tick),
            HudSwing::builtin_hard().at(tick),
            "body tick {tick}"
        );
        assert_eq!(
            bar.at(tick),
            HudSwing::builtin_hard_bar().at(tick),
            "bar tick {tick}"
        );
    }
}

#[test]
fn gmbase_without_the_jump_labels_is_rejected() {
    let scene = |labels: serde_json::Value| {
        serde_json::from_value::<Scene>(json!({
            "name":"gmbase_00","exported_name":"gmbase_00","fps":60,
            "rect":[0,768,0,1360],"width":768,"height":1360,"labels":labels,
            "frames":[{"start":0,"count":1}],
            "tags":[{"kind":"place_object","tag_id":127,"index":0,"object_id":1,"depth":10,
                "update":false,"source_tag_id":1,"label_name":null,"blend":null,
                "movie_name":HudSwing::MOVIE,"projection":"none",
                "transform":{"a":1,"b":0,"c":0,"d":1,"tx":384,"ty":0,"tz":0},
                "mult_color":[1,1,1,1],"add_color":[0,0,0,0],"color_present":false,
                "has_transform":true,"has_color":false,"has_blend":false,
                "has_rotation_origin":false,"unhandled_flags":0}]
        }))
        .unwrap()
    };
    let error = HudSwing::compile(&scene(json!({}))).unwrap_err();
    assert!(error.contains("\"on\" label"), "{error}");
    let error = HudSwing::compile(&scene(json!({"on": 0}))).unwrap_err();
    assert!(error.contains("\"off\" label"), "{error}");
}

#[test]
fn selected_movie_visits_transformed_textured_triangles_in_frame_order() {
    let place = |i, x| {
        json!({
            "kind":"place_object","tag_id":127,"index":i,"object_id":1,"depth":1,
            "source_tag_id":1,"update":i!=1,"projection":"none",
            "matrix_parts":{"translate":true},
            "transform":{"a":1,"d":1,"b":0,"c":0,"tx":x,"ty":4,"tz":0},
            "mult_color":[1,1,1,1],"add_color":[0,0,0,0],"color_present":false,
            "has_transform":true,"has_color":false,"has_blend":true,"blend":8,
            "has_rotation_origin":false,"unhandled_flags":0
        })
    };
    let json=json!({"ir_version":1,"archive":"custom","scenes":[{
        "name":"meter","exported_name":"meter","fps":60,"rect":[0,16,0,8],"width":16,"height":8,
        "frames":[{"start":0,"count":2},{"start":2,"count":1}],
        "tags":[{"kind":"shape","tag_id":132,"index":0,"shape_id":1,"reference":"tile"},place(1,4),place(2,12)],
        "shapes":{"1":{"bounds":[0,8,0,8],"vertex_points":[[0,0],[8,0],[0,8]],
            "render_params":[{"mode":4,"flags":3,"tex_index":0,"tex2_index":0,"texture":"synthetic_tile",
            "local_uv":[[0,0],[1,0],[0,1]],"tri_count":3,"indices":[0,1,2],"rgba":"ffffffff"}]}}
    }]}).to_string();
    let compiled =
        compile_archive_with_bindings(&json, "custom", &[(ClearGauge, "meter"), (Keep, "absent")])
            .unwrap();
    assert_eq!(compiled.clips.len(), 1);
    let (role, clip) = &compiled.clips[0];
    assert_eq!(role.slot(), "hud.style");
    assert_eq!(clip.textures, ["synthetic_tile"]);
    assert_eq!(clip.frame_count(), 2);
    let mut buffer = Vec::with_capacity(1);
    for (tick, x) in [(0, -1.), (1, 0.), (2, -1.)] {
        buffer.clear();
        clip.visit_triangles(tick, |texture, blend, mult, add, tri| {
            assert_eq!(texture, Some(0));
            assert_eq!(blend, 8);
            assert_eq!(mult, [1.; 4]);
            assert_eq!(add, [0.; 4]);
            buffer.push(tri);
        });
        assert_eq!(
            buffer,
            [[[x, -1., 0., 0.], [x + 1., -1., 1., 0.], [x, 1., 0., 1.]]]
        );
    }
}

#[test]
fn unbounded_legacy_families_use_primary_slots() {
    for (archive, role, scene) in [
        ("gmframe_42", FrameDown, "frame_down"),
        ("gmbg_201", BackgroundClear, "gmbg_01"),
        ("gmexp_75", SlideHit, "exp1_bigbang"),
        ("gmobject", SwitchLongTail, "eff_long_tail_swich"),
        ("gmparts", StageDamageBlue, "exp_damage_blue"),
        ("gmparts", StageDamageRed, "exp_damage_red"),
    ] {
        assert!(Role::legacy_bindings(archive).contains(&(role, scene)));
        assert_eq!(Role::named(&format!("{role:?}")), Some(role));
    }
    assert_eq!(Role::named("unbound"), None);
}

fn nested_color_scene() -> Scene {
    let place = |source, index| {
        json!({
            "kind":"place_object","tag_id":127,"index":index,"object_id":1,"depth":1,
            "source_tag_id":source,"update":false,"projection":"none",
            "transform":{"a":1,"b":0,"c":0,"d":1,"tx":0,"ty":0,"tz":0},
            "mult_color":[1,1,1,1],"add_color":[0,0,0,0],"color_present":false,
            "has_transform":true,"has_color":false,"has_blend":false,
            "has_rotation_origin":false,"unhandled_flags":0
        })
    };
    let mut green = place(1, 1);
    green["update"] = json!(true);
    green["has_color"] = json!(true);
    green["color_parts"] = json!({"mult":true});
    green["mult_color"] = json!([0, 1, 0, 1]);
    serde_json::from_value(json!({
        "name":"swich_long_body_on","exported_name":"swich_long_body_on","fps":60,
        "rect":[0,8,0,8],"width":8,"height":8,"labels":{"on":4,"off":0},
        "frames":[{"start":0,"count":4},{"start":4,"count":0},{"start":4,"count":0},
                  {"start":4,"count":0},{"start":4,"count":0}],
        "tags":[
            {"kind":"shape","tag_id":132,"index":0,"shape_id":1,"reference":"tile"},
            {"kind":"define_sprite","tag_id":121,"index":1,"sprite_id":2,"labels":{},
             "frames":[{"start":0,"count":1},{"start":1,"count":1},{"start":2,"count":0}],
             "tags":[place(1,0),green]},
            {"kind":"define_sprite","tag_id":121,"index":2,"sprite_id":3,"labels":{},
             "frames":[{"start":0,"count":1},{"start":1,"count":0},{"start":1,"count":0}],
             "tags":[place(2,0)]},place(3,3)],
        "shapes":{"1":{"bounds":[0,8,0,8],"vertex_points":[[0,0],[8,0],[0,8]],
             "render_params":[{"mode":4,"flags":9,"tex_index":0,"tex2_index":0,"tri_count":3,
             "indices":[0,1,2],"rgba":"ffffffff","blend_color":[1,1,1,1]}]}}
    }))
    .unwrap()
}

#[test]
fn looping_materials_follow_children_beyond_a_single_root_frame() {
    let mut scene = nested_color_scene();
    scene.labels.clear();
    scene.frames.truncate(1);
    for role in [
        HoldLoop,
        LongTailRed,
        LongTailBlue,
        TopRingGlow,
        Background,
        SlideSmallBlue,
        CardSelect,
    ] {
        let clip = Animation::compile(&scene, Some(role)).unwrap();
        for tick in [0, 1, 2, 3, 10_000, 1, 0] {
            let draw = &clip.draws[clip.frames.sample(tick).start];
            let expected = if tick % 3 == 0 {
                [1.; 4]
            } else {
                [0., 1., 0., 1.]
            };
            assert_eq!(
                clip.vertices[draw.vertices.start as usize].mult, expected,
                "{role:?} at {tick}"
            );
        }
    }
    assert_eq!(
        Animation::compile(&scene, Some(Ready))
            .unwrap()
            .frame_count(),
        1
    );
}

#[test]
fn sampled_frame_keys_track_authored_ranges_not_raw_ticks() {
    let frames = AnimationFrames {
        active: FrameTrack {
            ranges: vec![0..2, 2..6],
            repeat_from: 1,
        },
        idle: Some(FrameTrack {
            ranges: vec![6..8, 8..10],
            repeat_from: 1,
        }),
        off_label: true,
        on_label: true,
    };
    assert_eq!(frames.sample_key(1), frames.sample_key(2));
    assert_eq!(frames.sample_key(-2), frames.sample_key(-3));
    assert_ne!(frames.sample_key(0), frames.sample_key(1));
    assert_ne!(frames.sample_key(1), frames.sample_key(-1));
}

#[test]
fn empty_and_exhausted_frame_tracks_fall_back_without_panicking() {
    let empty = AnimationFrames::default();
    assert_eq!(empty.sample(0), 0..0);
    assert_eq!(empty.sample(-1), 0..0);
    assert_eq!(empty.sample(i32::MAX), 0..0);

    let exhausted = FrameTrack {
        ranges: vec![0..2, 2..5],
        repeat_from: 2,
    };
    assert_eq!(exhausted.sample(0), 0..2);
    assert_eq!(exhausted.sample(1), 2..5);
    assert_eq!(exhausted.sample(2), 2..5);
    assert_eq!(exhausted.sample(999), 2..5);
}

#[test]
fn just_reflec_head_mask_dummies_are_not_visible_bindings() {
    assert!(
        !BINDINGS
            .iter()
            .any(|(_, _, name)| name.starts_with("eff_just_head_")),
        "eff_just_head_*_01 carry the aep_mask_dummy export tag, not drawable art"
    );
}

#[test]
fn unplaced_sprite_definitions_stay_out_of_the_display_list() {
    let scene: Scene = serde_json::from_value(json!({
        "name":"eff_just_head_red_01","exported_name":"eff_just_head_red_01","fps":60,
        "rect":[0,16,0,16],"width":16,"height":16,"labels":{},
        "frames":[{"start":0,"count":1},{"start":1,"count":0}],
        "tags":[
            {"kind":"shape","tag_id":132,"index":0,"shape_id":5,
             "reference":"eff_just_head_red_01_shape5"},
            {"kind":"define_sprite","tag_id":121,"index":1,"sprite_id":6,"labels":{},
             "frames":[{"start":0,"count":1}],
             "tags":[{
                 "kind":"place_object","tag_id":127,"index":0,"object_id":1,"depth":1,
                 "source_tag_id":5,"update":false,"projection":"affine",
                 "transform":{"a":1,"b":0,"c":0,"d":1,"tx":0,"ty":0,"tz":0},
                 "mult_color":[1,1,1,1],"add_color":[0,0,0,0],
                 "color_present":false,"has_transform":true,"has_color":false,
                 "has_blend":false,"has_rotation_origin":false,"unhandled_flags":0
             }]}
        ],
        "shapes":{"5":{
            "bounds":[0,16,0,16],
            "vertex_points":[[0,0],[16,0],[0,16],[16,16]],
            "render_params":[{"mode":4,"flags":9,"tex_index":255,"tex2_index":255,
                "tri_count":6,"rgba":"ff00ffff","blend_color":[1,0,1,1],
                "indices":[0,1,2,2,1,3]}]
        }},
        "exported_tags":{"aep_mask_dummy":6,"aeplibset":3,"eff_just_head_red_01":8}
    }))
    .unwrap();
    let clip = Animation::compile(&scene, None).unwrap();
    assert!(
        clip.draws.is_empty(),
        "a sprite that the root never places must not emit leaf draws"
    );
}

#[test]
fn switch_labels_seek_the_new_display_list_before_drawing() {
    let scene = nested_color_scene();
    let clip = Animation::compile(&scene, Some(Role::SwitchBodyOn)).unwrap();
    let color =
        |range: &Range<usize>| clip.vertices[clip.draws[range.start].vertices.start as usize].mult;
    assert_eq!(color(&clip.frames.sample(-1)), [1.; 4]);
    assert_eq!(color(&clip.frames.sample(-2)), [0., 1., 0., 1.]);
    assert_eq!(color(&clip.frames.sample(-6)), [1.; 4]);
    // Both children were placed at frame zero. At frame four each has
    // reached offset 4 % 3, where the inner triangle is green.
    assert_eq!(color(&clip.frames.sample(0)), [0., 1., 0., 1.]);
    let mut frames = clip.frames;
    // A MISS at age 30 follows an ON command at age 20.
    assert_eq!(frames.switch_tick(31, Some(11), 1), !1);
    frames.off_label = false;
    assert_eq!(frames.switch_tick(31, Some(11), 1), 11);
    assert_eq!(frames.switch_tick(31, None, 1), !31);
    frames.on_label = false;
    assert_eq!(frames.switch_tick(31, Some(11), 1), !31);
}

#[test]
fn installed_switch_labels_preserve_the_visible_frames() {
    let Some(root) = anim_dir("RB_ANIM_DIR") else {
        return;
    };
    let path = std::path::Path::new(&root).join("gmobject.anim.json");
    let package = AnimPackage::parse(&std::fs::read_to_string(path).unwrap()).unwrap();
    for &(role, _, name) in BINDINGS {
        let count = match role {
            SwitchHeadOn | SwitchHeadOff => 40,
            SwitchBodyOn | SwitchBodyOff | SwitchTail => 30,
            _ => continue,
        };
        let clip = Animation::compile(package.scene(name).unwrap(), Some(role)).unwrap();
        if matches!(role, SwitchBodyOn | SwitchBodyOff | SwitchTail) {
            for (tick, base) in [(!0, 128), (0, 255), (16, 255), (!8, 128), (0, 255)] {
                let draws = &clip.draws[clip.frames.sample(tick)];
                let draw = draws.iter().find(|draw| draw.texture.is_some()).unwrap();
                let vertex = &clip.vertices[draw.vertices.start as usize];
                assert_eq!(
                    (vertex.mult[3] * 255.0).round() as u8,
                    base,
                    "{name} {tick}"
                );
            }
        }
        let distinct_frames = |off| {
            let mut seen = std::collections::HashSet::new();
            for age in 0..180 {
                let tick = if off { !age } else { age };
                let draws = &clip.draws[clip.frames.sample(tick)];
                let frame: Vec<_> = draws
                    .iter()
                    .map(|d| {
                        let r = d.vertices.start as usize..d.vertices.end as usize;
                        (
                            d.texture,
                            d.blend as u8,
                            bytemuck::cast_slice::<_, u8>(&clip.vertices[r]),
                        )
                    })
                    .collect();
                seen.insert(frame);
            }
            seen.len()
        };
        // Counted independently by stepping and flattening the two labels.
        assert_eq!(distinct_frames(true), 1, "{name} off");
        assert_eq!(distinct_frames(false), count, "{name} on");
    }
}

#[test]
fn installed_bindings_sample_every_tick_and_negative_age() {
    let Some(root) = anim_dir("RB_ANIM_DIR") else {
        return;
    };
    let archives: std::collections::BTreeSet<_> =
        BINDINGS.iter().map(|(_, archive, _)| *archive).collect();
    let mut clips = 0;
    for archive in archives {
        let path = root.join(format!("{archive}.anim.json"));
        if !path.is_file() {
            continue;
        }
        let compiled = compile_archive(&std::fs::read_to_string(&path).unwrap(), archive).unwrap();
        for (role, clip) in compiled.clips {
            for tick in (0..600).chain(-600..0) {
                let range = clip.frames.sample(tick);
                assert!(
                    range.start <= range.end && range.end <= clip.draws.len(),
                    "{archive}/{role:?} tick {tick}: {range:?} exceeds {} draws",
                    clip.draws.len()
                );
            }
            clips += 1;
        }
    }
    assert!(clips > 0, "RB_ANIM_DIR has no compilable BINDINGS clips");
}

#[test]
fn installed_stage_frames_preserve_the_independent_timer_cycle() {
    let Some(root) = anim_dir("RB_ANIM_DIR") else {
        return;
    };
    for &(role, archive, _) in BINDINGS
        .iter()
        .filter(|(r, _, _)| Role::STAGE_FRAMES.contains(r))
    {
        let path = std::path::Path::new(&root).join(format!("{archive}.anim.json"));
        if !path.is_file() {
            continue;
        }
        let (_, clip) = compile_archive(&std::fs::read_to_string(path).unwrap(), archive)
            .unwrap()
            .clips
            .into_iter()
            .find(|(r, _)| *r == role)
            .unwrap();
        let timer = |tick| {
            clip.draws[clip.frames.sample(tick)]
                .iter()
                .filter_map(|d| d.texture.map(|index| &clip.textures[index]))
                .find(|name| name.starts_with("timer_eff_"))
                .unwrap()
        };
        let period: std::collections::BTreeSet<_> = (0..112).map(timer).collect();
        assert_eq!(period.len(), 56, "{archive}");
        for tick in 0..224 {
            assert_eq!(timer(tick), timer(tick + 112), "{archive} at {tick}");
        }
        assert_eq!(clip.frame_textures.len(), 6, "{archive} named slots");
    }
}

#[test]
fn installed_full_scene_geometry() {
    let Some(root) = std::env::var_os("RB_FULL_ANIM_DIR") else {
        return;
    };
    let mut count = 0;
    for entry in std::fs::read_dir(root).unwrap() {
        let path = entry.unwrap().path();
        if !path
            .file_name()
            .unwrap()
            .to_string_lossy()
            .ends_with(".anim.json")
        {
            continue;
        }
        let package = AnimPackage::parse(&std::fs::read_to_string(&path).unwrap()).unwrap();
        for scene in package.scenes {
            let clip = Animation::compile(&scene, None)
                .unwrap_or_else(|error| panic!("{}/{}: {error}", package.archive, scene.name));
            assert_eq!(clip.frame_count(), scene.frames.len());
            count += 1;
        }
    }
    assert_eq!(count, 652);
}

#[test]
fn stage_effects_with_additive_roots_apply_it_to_the_whole_movie() {
    let scene = serde_json::from_value(json!({
        "name":"exp_damage","exported_name":"exp_damage","fps":60,
        "rect":[10,30,10,30],"width":20,"height":20,
        "frames":[{"start":1,"count":1}],
        "tags":[
            {"kind":"shape","tag_id":132,"index":0,"shape_id":1,"reference":"triangle"},
            {"kind":"place_object","tag_id":127,"index":1,"object_id":1,"depth":1,
             "update":false,"source_tag_id":1,"projection":"none",
             "transform":{"a":1,"d":1,"b":0,"c":0,"tx":20,"ty":20,"tz":0},
             "mult_color":[1,1,1,1],"add_color":[0,0,0,0],"color_present":false,
             "has_transform":true,"has_color":false,"has_blend":false,
             "has_rotation_origin":false,"unhandled_flags":0}
        ],
        "shapes":{"1":{"bounds":[0,20,0,20],"vertex_points":[[0,0],[20,0],[10,20]],
            "render_params":[{"mode":4,"flags":9,"tex_index":0,"tex2_index":0,
            "tri_count":3,"indices":[0,1,2],"rgba":"000000ff","blend_color":[0,0,0,1]}]}}
    }))
    .unwrap();
    for role in [
        Hit,
        HitAlternate,
        SlideHit,
        SlideHitAlternate,
        Keep,
        Damage,
        TopRingGlow,
        DamageLowerRed,
        DamageLowerBlue,
        DamageUpperRed,
        DamageUpperBlue,
    ] {
        let clip = Animation::compile(&scene, Some(role)).unwrap();
        assert!(matches!(clip.draws[0].blend, Blend::Add));
        assert!(clip.vertices.iter().all(|v| v.mult == [0.0, 0.0, 0.0, 1.0]));
        assert!(clip.vertices.iter().any(|v| v.position[1] < 0.0));
        assert!(clip.vertices.iter().any(|v| v.position[1] > 0.0));
    }
    let standalone = Animation::compile(&scene, None).unwrap();
    assert!(matches!(standalone.draws[0].blend, Blend::Normal));
}
