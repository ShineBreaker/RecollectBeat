//! Result digits are separate CULSpriteNumber2 instances attached to named
//! movies of result_score_00 (0x100f6890, 0x10072330). Preserve their parent
//! transforms while replacing the example numbers with the player's result.
use rbafp::{Scene, SceneInstance};
use serde::Serialize;
use std::collections::BTreeMap;

const SCORE_SLOTS: &[&str] = &[
    "you",
    "name",
    "result_rank",
    "newrecord",
    "friend_card_waku",
    "characard_s",
    "result_sc",
    "sc_ju",
    "sc_gr",
    "sc_go",
    "sc_ke",
    "sc_mi",
    "sc_jr_01",
    "sc_jr_00",
    "sc_mc_01",
    "sc_mc_00",
    "sc_ar",
    "sc_ars",
    "just",
    "justref",
];

#[derive(Default, Serialize)]
pub struct ScorePanel {
    pub period: usize,
    pub repeat_from: usize,
    pub frames: Vec<PanelFrame>,
}

#[derive(Serialize)]
pub struct PanelFrame {
    pub tick: usize,
    // Row-major Android canvas matrix (including perspective), followed by alpha.
    pub slots: BTreeMap<&'static str, [f32; 10]>,
}

impl ScorePanel {
    pub(super) fn read(scene: &Scene) -> Result<Self, String> {
        let names: &[&'static str] = match scene.name.as_str() {
            "result" => &["music", "score_you_00", "score_you_01", "score_rival"],
            "result_score_00" => SCORE_SLOTS,
            "result_score_01" => &[
                "sc_jc_a_00",
                "sc_jc_a_01",
                "sc_jc_r_00",
                "sc_jc_r_01",
                "sc_jc_b_00",
                "sc_jc_b_01",
                "sc_jc_up",
                "sc_jc_up_00",
                "sc_sp",
                "sc_sps",
                "sc_spd",
                "sc_tsp",
                "sc_tsps",
                "sc_tspd",
            ],
            "main_dif" | "music_main_dif" => &[
                "main_dif_base",
                "main_dif_select_eff",
                "main_dif_select",
                "main_difas",
                "main_skillas_01",
                "main_skillas_10",
                "main_dif_title",
            ],
            "main" => &[
                "main_dif_b",
                "main_dif_m",
                "main_dif_h",
                "main_dif_wh",
                "main_change_bt",
            ],
            "music_main" => &[
                "clear",
                "result_next_bt",
                "bpm",
                "main_music_name",
                "main_art_name",
                "mj",
                "main_mj_base",
                "main_dif_b",
                "main_dif_m",
                "main_dif_h",
                "main_dif_wh",
            ],
            name => return Err(format!("unknown result layout {name}")),
        };
        let mut movie = SceneInstance::new(scene).map_err(|e| e.to_string())?;
        let mut panel = Self::default();
        let mut cycle = super::TimelineCycle::new(scene.frames.len());
        for tick in 0.. {
            movie.step().map_err(|e| e.to_string())?;
            if let Some(start) = cycle.observe(tick, &movie.root)? {
                panel.period = tick;
                panel.repeat_from = start;
                break;
            }
            let mut slots = BTreeMap::new();
            for object in &movie.root.placed {
                let Some(&slot) = names
                    .iter()
                    .find(|&&s| Some(s) == object.movie_name.as_deref())
                else {
                    continue;
                };
                let mut m = movie.root.placement_matrix(object);
                // K189. The UI places these replacements by their centre. The
                // skin may attach that same bitmap using a different pivot.
                let centre = match slot {
                    "main_dif_select_eff"
                    | "main_dif_b"
                    | "main_dif_m"
                    | "main_dif_h"
                    | "main_dif_wh" => Some([40., 40.]),
                    "main_dif_base" => Some([29., 29.]),
                    "main_dif_title" => Some([25., 12.]),
                    "main_difas" => Some([18., 16.]),
                    "main_skillas_01" | "main_skillas_10" => Some([10., 16.]),
                    "main_dif_select" => Some([39., 31.]),
                    // K194. The button plate is the 102 x 20 textured quad of
                    // main_change_bt_00/_01, centred in the 106 x 24 scene.
                    "main_change_bt" => Some([51., 10.]),
                    _ => None,
                };
                if let (Some([cx, cy]), Some([x, y, ..])) =
                    (centre, object.rotation_origin.as_deref())
                {
                    m = m.multiply(rbafp::eval::Matrix {
                        tx: cx - x,
                        ty: cy - y,
                        ..rbafp::eval::Matrix::IDENTITY
                    });
                }
                let [p, q, w] = m.denominator;
                let alpha = if object.visible {
                    object.mult_color[3]
                } else {
                    0.0
                };
                slots.insert(slot, [m.a, m.c, m.tx, m.b, m.d, m.ty, p, q, w, alpha]);
            }
            if panel.frames.last().is_none_or(|f| f.slots != slots) {
                panel.frames.push(PanelFrame { tick, slots });
            }
        }
        Ok(panel)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn replacement_slots_move_fade_and_leave_the_display_list() {
        let placed = json!({
            "kind":"place_object","tag_id":127,"index":0,"object_id":1,"depth":2,
            "source_tag_id":1,"movie_name":"sc_ju","update":false,"projection":"affine",
            "transform":{"a":1,"b":0,"c":0,"d":1,"tx":20,"ty":30,"tz":0},
            "mult_color":[1,1,1,1],"add_color":[0,0,0,0],"color_present":true,
            "has_color":true,"has_transform":true,"has_blend":false,
            "has_rotation_origin":false,"unhandled_flags":0
        });
        let mut moved = placed.clone();
        moved["index"] = json!(1);
        moved["update"] = json!(true);
        moved["source_tag_id"] = json!(null);
        moved["transform"]["tx"] = json!(70);
        moved["matrix_parts"] = json!({"translate":true});
        moved["mult_color"][3] = json!(0.25);
        let scene = serde_json::from_value(json!({
            "name":"result_score_00","exported_name":"result_score_00","width":376,"height":636,
            "rect":[0,376,0,636],"fps":60,"imported_tags":{"1":["aeplib","aeplib"]},
            "frames":[{"start":0,"count":1},{"start":1,"count":0},{"start":1,"count":1},
                      {"start":2,"count":1}],
            "tags":[placed,moved,{"kind":"remove_object","tag_id":128,"index":2,"depth":2,"object_id":1}]
        })).unwrap();
        let panel = ScorePanel::read(&scene).unwrap();
        assert_eq!((panel.period, panel.repeat_from), (4, 0));
        assert_eq!(
            panel.frames.iter().map(|f| f.tick).collect::<Vec<_>>(),
            [0, 2, 3]
        );
        assert_eq!(
            panel.frames[0].slots["sc_ju"],
            [1., 0., 20., 0., 1., 30., 0., 0., 1., 1.]
        );
        assert_eq!(
            panel.frames[1].slots["sc_ju"],
            [1., 0., 70., 0., 1., 30., 0., 0., 1., 0.25]
        );
        assert!(panel.frames[2].slots.is_empty());
    }

    #[test]
    fn result_panels_follow_their_own_slots_after_the_root_stops() {
        let Some(dir) = std::env::var_os("RB_FULL_ANIM_DIR") else {
            return;
        };
        let json =
            std::fs::read_to_string(std::path::Path::new(&dir).join("result.anim.json")).unwrap();
        let package = rbafp::AnimPackage::parse(&json).unwrap();
        let root = ScorePanel::read(package.scene("result").unwrap()).unwrap();
        assert_eq!(root.frames.len(), 1);
        for (name, x, y) in [
            ("music", 384., 247.),
            ("score_you_01", 198., 1145.),
            ("score_you_00", 198., 717.),
            ("score_rival", 570., 717.),
        ] {
            assert_eq!(
                root.frames[0].slots[name],
                [1., 0., x, 0., 1., y, 0., 0., 1., 1.]
            );
        }
    }

    #[test]
    fn normal_score_card_and_collection_slots_match_the_cabinet() {
        let Some(dir) = std::env::var_os("RB_FULL_ANIM_DIR") else {
            return;
        };
        let json =
            std::fs::read_to_string(std::path::Path::new(&dir).join("result.anim.json")).unwrap();
        let package = rbafp::AnimPackage::parse(&json).unwrap();
        let panel = ScorePanel::read(package.scene("result_score_00").unwrap()).unwrap();
        assert_eq!(panel.frames.len(), 1);
        let slots = &panel.frames[0].slots;
        assert_eq!(slots.len(), SCORE_SLOTS.len());
        let details = ScorePanel::read(package.scene("result_score_01").unwrap()).unwrap();
        assert_eq!(details.frames.len(), 1);
        assert_eq!(details.frames[0].slots.len(), 14);
        assert_eq!(details.frames[0].slots["sc_jc_r_01"][2], 121.);
        assert_eq!(details.frames[0].slots["sc_tsp"][5], 206.);
        let music = ScorePanel::read(package.scene("music_main").unwrap()).unwrap();
        assert_eq!(music.frames[0].slots["result_next_bt"][5], 207.);
        assert_eq!(
            slots["result_sc"],
            [1., 0., 333., 0., 1., 337., 0., 0., 1., 1.]
        );
        assert_eq!(slots["sc_mc_01"][2], 257.);
        assert_eq!(slots["sc_mc_00"][2], 340.);
    }
}
