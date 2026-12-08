//! Scene-note instance emission for the wgpu renderer.
//!
//! This module owns the mapping from `rbviewer_core::SceneNote` to textured or fallback note
//! instances. GPU resource creation and background construction stay in the parent renderer.

use std::collections::HashMap;
use std::sync::LazyLock;

use rbviewer_core::{scene::Kind, Scene, SceneNote};

use super::note_animation::NoteClips;
use super::primitives::{
    note_color, push_rect, push_rotated_rect, push_sprite, push_sprite_rotated,
};
use super::{Instance, MultiFx, Skin};
use crate::animation::Role;

/// Emit one belt for each logical link, using the active scene's note indices.
pub(super) fn push_chain_links(
    out: &mut Vec<Instance>,
    scene: &Scene,
    surface_srgb: bool,
    skin: Option<&Skin>,
    visible: &HashMap<u32, usize>,
) {
    // The texture queues draw blue at AFP priority 34 and red at 35 (K138).
    for red in [false, true] {
        for note in scene.notes.iter().filter(|note| note.red == red) {
            let Some(next) = note.chain_next_index().and_then(|id| visible.get(&id)) else {
                continue;
            };
            push_chain_link(out, note, &scene.notes[*next], skin, surface_srgb);
        }
    }
}

fn push_chain_link(
    out: &mut Vec<Instance>,
    note: &SceneNote,
    next: &SceneNote,
    skin: Option<&Skin>,
    surface_srgb: bool,
) {
    // K138, 0x10158a60 / 0x1015d0f0. The belt uses the two integer head
    // positions. It is suppressed below half an orb diameter.
    let dx = next.x - note.x;
    let dy = next.y - note.y;
    let length = (dx * dx + dy * dy).sqrt();
    if length < 36.0 {
        return;
    }
    let (role, name, rgb) = if note.red {
        ("chain_local", "eff_chain_red", [0.82, 0.03, 0.44])
    } else {
        ("chain_opponent", "eff_chain_blue", [0.03, 0.61, 0.83])
    };
    let alpha = note.opacity() * next.opacity();
    let rotation = (-dx).atan2(-dy);
    if let Some((sk, sprite)) = skin.and_then(|sk| Some((sk, sk.role_or(role, name)?))) {
        // Anchor (3, 2) is bottom centre. The native 46 px image spans the
        // chord. A shorter replacement ends proportionally closer to its owner.
        let ratio = sprite.h as f32 / 46.0;
        push_sprite_rotated(
            out,
            note.x + dx * (0.5 * ratio),
            note.y + dy * (0.5 * ratio),
            sprite.w as f32,
            length * ratio,
            sprite,
            sk.atlas_w,
            sk.atlas_h,
            [1.0, 1.0, 1.0, alpha],
            surface_srgb,
            rotation,
            true,
        );
    } else {
        push_rotated_rect(
            out,
            note.x + dx * 0.5,
            note.y + dy * 0.5,
            14.0,
            length,
            6.0,
            [rgb[0], rgb[1], rgb[2], alpha],
            surface_srgb,
            rotation,
        );
        out.last_mut().unwrap().flags |= 8;
    }
}

fn push_textured_note(
    out: &mut Vec<Instance>,
    note: &SceneNote,
    skin: &Skin,
    surface_srgb: bool,
    scale: f32,
) -> bool {
    let (note_x, note_y) = note_position(note);
    // Role side and sprite colour follow the object's chart-side colour identity (`red`), not
    // the local player's side. Reflections retain their colour while crossing the field.
    let alpha = note.opacity();
    let tint = [1.0, 1.0, 1.0, alpha];

    // Opponent slides use the round material. Older atlases can also use it as a fallback.
    let colors = if note.gold {
        [
            ("gold_local", "obj_gold_red"),
            ("gold_opponent", "obj_gold_blue"),
        ]
    } else if note.top {
        [
            ("top_local", "obj_top_red"),
            ("top_opponent", "obj_top_blue"),
        ]
    } else if note.head_kind == Kind::Slide {
        [
            ("slide_local", "obj_normal_red"),
            ("slide_opponent", "obj_normal_blue"),
        ]
    } else {
        [
            ("tap_local", "obj_normal_red"),
            ("tap_opponent", "obj_normal_blue"),
        ]
    };
    let (role, fallback) = colors[usize::from(!note.red)];
    let Some(sprite) = skin.role_or(role, fallback) else {
        return false;
    };
    let w = sprite.w as f32 * scale;
    let h = sprite.h as f32 * scale;
    push_sprite_rotated(
        out,
        note_x,
        note_y,
        w,
        h,
        sprite,
        skin.atlas_w,
        skin.atlas_h,
        tint,
        surface_srgb,
        note.body_angle,
        false,
    );
    true
}

/// Simultaneous-hit ring overlay (同時押しエフェクト) for one object. With a skin the arcade
/// ring sprites draw at their native size scaled by the object-size factor: スタンダード is the
/// flat gold or chart-coloured ring, クラシック the additive flare. The
/// geometry fallback fakes the ring with a translucent gold halo disc; classic adds a second,
/// larger and dimmer halo standing in for the flare.
pub(super) fn push_douji_rings(
    out: &mut Vec<Instance>,
    note: &SceneNote,
    skin: Option<&Skin>,
    surface_srgb: bool,
    scale: f32,
    style: MultiFx,
) {
    if !note.simultaneous_ring && note.switch_rings.is_empty() {
        return;
    }
    let scale = scale * (0.7 + 0.3 * note.entry_alpha());
    let opacity = note.opacity();
    let mut draw = |(x, y), diagonal: bool, alpha: f32| {
        let start = out.len();
        let (role, fallback) = match (style, diagonal, note.red) {
            (MultiFx::Classic, ..) => ("douji_ring_classic", "eff_douji_classic"),
            (_, true, true) => ("douji_ring_diagonal_red", "eff_douji_naname_red"),
            (_, true, false) => ("douji_ring_diagonal_blue", "eff_douji_naname_blue"),
            _ => ("douji_ring", "eff_douji_normal"),
        };
        if let Some((sk, sprite)) = skin.and_then(|sk| {
            let sprite = sk
                .role_or(role, fallback)
                .or_else(|| sk.role_or("douji_ring", "eff_douji_normal"))?;
            Some((sk, sprite))
        }) {
            push_sprite(
                out,
                x,
                y,
                sprite.w as f32 * scale,
                sprite.h as f32 * scale,
                sprite,
                sk.atlas_w,
                sk.atlas_h,
                [1.0, 1.0, 1.0, alpha],
                surface_srgb,
            );
        } else {
            let diameter = 72.0 * scale * if note.top { 0.88 } else { 1.0 };
            if style == MultiFx::Classic {
                push_rect(
                    out,
                    x,
                    y,
                    diameter * 1.75,
                    diameter * 1.75,
                    diameter * 0.88,
                    [1.0, 0.9, 0.45, 0.14 * alpha],
                    surface_srgb,
                );
            }
            push_rect(
                out,
                x,
                y,
                diameter * 1.32,
                diameter * 1.32,
                diameter * 0.66,
                [1.0, 0.82, 0.25, 0.34 * alpha],
                surface_srgb,
            );
        }
        // 0x10157bb0 uses additive blending for all three classic variants.
        if style == MultiFx::Classic {
            for instance in &mut out[start..] {
                instance.flags |= 8;
            }
        }
    };
    // 0x10159551 passes +0xc0 into 0x10155a00. 0x10179f18 computes cosine.
    if note.simultaneous_ring {
        let pulse = if style == MultiFx::Classic {
            0.85 + 0.15 * (note.c0 as f32 / 5.0).cos()
        } else {
            1.0
        };
        draw(note_position(note), note.diagonal_ring, pulse * opacity);
    }
    // 0x10157135 passes the switch renderer's alpha directly for each marker.
    for ring in &note.switch_rings {
        draw(ring.position, ring.diagonal, opacity);
    }
}

/// K140: the head uses the runtime slide selector before the TOP flag. Switch
/// boundaries use the ordinary marker with full opacity (0x10157174).
pub(super) fn push_collection_marks(
    out: &mut Vec<Instance>,
    note: &SceneNote,
    clips: NoteClips,
    skin: Option<&Skin>,
    object_scale: f32,
    surface_srgb: bool,
) {
    // K140/K165: the history marker has its own effect pool and follows the
    // head or SO action point. A partial imported package can replace any one.
    let mut draw = |role, pos: (f32, f32), age: i32, scale, alpha| {
        if clips.sprite(out, role, pos, age, scale, 0.0, alpha) {
            return;
        }
        let Some(sk) = skin else {
            return;
        };
        let (sprite, w, h, angle) = match role {
            Role::CollectionBig | Role::CollectionSmall => {
                let (roles, originals, width) = if role == Role::CollectionBig {
                    (
                        [
                            "collection_wide_big_2",
                            "collection_wide_big_1",
                            "collection_wide_big_0",
                        ],
                        ["ef_jc_bigbang_02", "ef_jc_bigbang_01", "ef_jc_bigbang_00"],
                        400.0,
                    )
                } else {
                    (
                        [
                            "collection_wide_small_2",
                            "collection_wide_small_1",
                            "collection_wide_small_0",
                        ],
                        [
                            "ef_jc_bigbang_s_02",
                            "ef_jc_bigbang_s_01",
                            "ef_jc_bigbang_s_00",
                        ],
                        280.0,
                    )
                };
                let pose = age.rem_euclid(15) as usize / 5;
                let Some(&cell) = sk.role_or(roles[pose], originals[pose]) else {
                    return;
                };
                (cell, width, 100.0, 0.0)
            }
            _ => {
                let Some(&ring) = sk.role_or("collection_ring", "ef_jc_ring") else {
                    return;
                };
                let frame = age.rem_euclid(62).min(60) as f32;
                (ring, 88.0, 88.0, -std::f32::consts::TAU * frame / 61.0)
            }
        };
        push_sprite_rotated(
            out,
            pos.0,
            pos.1,
            w * scale,
            h * scale,
            &sprite,
            sk.atlas_w,
            sk.atlas_h,
            [1.0, 1.0, 1.0, alpha],
            surface_srgb,
            angle,
            true,
        );
    };
    if let Some(age) = note.collection_head {
        let role = match note.slide_variant {
            0 => Role::CollectionBig,
            1 => Role::CollectionSmall,
            _ if note.top => Role::CollectionTop,
            _ => Role::Collection,
        };
        draw(
            role,
            note_position(note),
            age,
            head_scale(note, object_scale),
            note.opacity(),
        );
    }
    for &(pos, age) in &note.collection_points {
        draw(Role::Collection, pos, age, object_scale, 1.0);
    }
}

fn head_scale(note: &SceneNote, object_scale: f32) -> f32 {
    // 0x10155a57..0x10155ae2 caps the requested size of local slide
    // artwork variants 5/6 before multiplying by the actor's entry scale.
    let object_scale =
        if note.is_slide() && note.local && !note.top && matches!(note.slide_variant, 0 | 1) {
            object_scale.min(1.0)
        } else {
            object_scale
        };
    object_scale * (0.7 + 0.3 * note.entry_alpha())
}

pub(super) fn note_position(note: &SceneNote) -> (f32, f32) {
    (note.x, note.y)
}

// K162: the playable, non-TOP slide selects one of four full-width movies.
// The static plate is horizontal; the additive child changes pose every two steps.
fn draw_slide(
    out: &mut Vec<Instance>,
    note: &SceneNote,
    skin: Option<&Skin>,
    clips: NoteClips,
    scale: f32,
    srgb: bool,
) -> bool {
    let (movie, role, name, glow_x_scale) = match (note.slide_variant, note.red) {
        (0, true) => (
            Role::SlideBigRed,
            "wide_big_local",
            "obj_bigbang_big_red",
            2.6992188,
        ),
        (0, false) => (
            Role::SlideBigBlue,
            "wide_big_opponent",
            "obj_bigbang_big_blue",
            2.6992188,
        ),
        (1, true) => (
            Role::SlideSmallRed,
            "wide_small_local",
            "obj_bigbang_small_red",
            1.7998047,
        ),
        (1, false) => (
            Role::SlideSmallBlue,
            "wide_small_opponent",
            "obj_bigbang_small_blue",
            1.7998047,
        ),
        _ => return false,
    };
    let (x, y) = note_position(note);
    let alpha = note.entry_alpha();
    if clips.sprite(out, movie, (x, y), note.age, scale, 0.0, alpha) {
        return true;
    }
    let Some((sk, plate)) = skin.and_then(|sk| Some((sk, sk.role_or(role, name)?))) else {
        return false;
    };
    let tint = [1.0, 1.0, 1.0, alpha];
    let first = out.len();
    push_sprite(
        out,
        x,
        y,
        plate.w as f32 * scale,
        plate.h as f32 * scale,
        plate,
        sk.atlas_w,
        sk.atlas_h,
        tint,
        srgb,
    );
    static SPARK_FRAMES: LazyLock<[String; 60]> =
        LazyLock::new(|| std::array::from_fn(|i| format!("eff_bt_{i:02}")));
    let pose = note.age.rem_euclid(120) as u32 / 2;
    let name = &SPARK_FRAMES[pose as usize];
    let glow = sk.role_or(name, name).copied().or_else(|| {
        sk.role("slide_sparks")
            .and_then(|sheet| sheet.cell(pose, 10, 6))
    });
    if let Some(glow) = glow {
        // K192: the parent places (46,15) at the head. Inside it, the 92x30
        // bitmap has a zero pivot, so its centre is already at that point.
        let w = 92.0 * glow_x_scale * scale;
        let h = 30.0 * 1.3994141 * scale;
        push_sprite_rotated(
            out, x, y, w, h, &glow, sk.atlas_w, sk.atlas_h, tint, srgb, 0.0, true,
        );
    }
    // Both AFP images clamp independently at the outermost texel (K192).
    for part in &mut out[first..] {
        part.flags |= super::CLAMP_SPRITE_EDGES;
    }
    true
}

pub(super) fn push_note(
    out: &mut Vec<Instance>,
    note: &SceneNote,
    surface_srgb: bool,
    skin: Option<&Skin>,
    scale: f32,
    clips: NoteClips,
) {
    // 0x1015b590 grows source objects over the waiting beat. Reflections
    // enter directly in flight with full scale and opacity.
    let scale = head_scale(note, scale);
    if note.is_slide()
        && note.local
        && !note.top
        && draw_slide(out, note, skin, clips, scale, surface_srgb)
    {
        return;
    }
    if note.head_kind == Kind::SwitchLong {
        super::switch::draw(out, note, skin, clips, scale, surface_srgb);
        return;
    }
    if note.head_kind == Kind::Long {
        super::hold::draw(out, note, skin, clips, scale, surface_srgb);
        return;
    }
    if skin.is_some_and(|sk| push_textured_note(out, note, sk, surface_srgb, scale)) {
        return;
    }
    fallback_head(out, note, scale, surface_srgb);
}

pub(super) fn fallback_head(
    out: &mut Vec<Instance>,
    note: &SceneNote,
    scale: f32,
    surface_srgb: bool,
) {
    let kind = note.head_kind;
    let alpha = note.opacity();
    let mut color = note_color(kind, note.top, note.red);
    color[3] *= alpha;
    // The exported arcade heads are 72x72 for taps, slides, long notes and switch notes. The
    // slide's wider judgement rectangle is an input rule, so it does not widen the sprite;
    // neither does `isset` — wide notes fly as ordinary round notes in the original game.
    let (w, h, r) = match kind {
        Kind::Long | Kind::Slide | Kind::SwitchLong => (72.0, 72.0, 20.0),
        Kind::Tap => (72.0, 72.0, 16.0),
    };
    let head_scale = scale * if note.top { 0.88 } else { 1.0 };
    push_rect(
        out,
        note_position(note).0,
        note_position(note).1,
        w * head_scale,
        h * head_scale,
        r * head_scale,
        color,
        surface_srgb,
    );
    // A small bright core makes simultaneous notes readable at a glance.
    let mut core = if note.gold {
        [1.0, 0.82, 0.18, 0.95]
    } else {
        [1.0, 1.0, 1.0, if note.red { 0.55 } else { 0.18 }]
    };
    core[3] *= alpha;
    push_rect(
        out,
        note_position(note).0,
        note_position(note).1,
        w * head_scale * 0.22,
        h.min(w) * head_scale * 0.22,
        4.0,
        core,
        surface_srgb,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::renderer::Sprite;
    use rbviewer_core::{time_at_frame, Mode, Options, Playback};

    fn synthetic_note() -> SceneNote {
        let chart = include_str!("../../../../viewer/tests/fixtures/synthetic.json");
        let mut play = Playback::from_json(chart, Options::default()).unwrap();
        play.advance_to(time_at_frame(play.runtime().note(0).arrival() - 3));
        play.scene().notes.remove(0)
    }

    #[test]
    fn source_heads_grow_from_seventy_percent_over_the_entry_beat() {
        let mut note = synthetic_note();
        note.kind = Kind::Tap.code();
        note.head_kind = Kind::Tap;
        note.gold = false;
        note.top = false;
        note.red = true;
        note.local = true;
        note.waiting = true;
        note.hold_beat_steps = 20.0;
        let skin = Skin::builtin();
        let sprite = skin.role_or("tap_local", "obj_normal_red").unwrap();
        for age in [0, 5, 10, 19, 20] {
            note.age = age;
            let mut out = Vec::new();
            push_note(&mut out, &note, false, Some(&skin), 1.0, NoteClips(None));
            let progress = age as f32 / 20.0;
            let scale = 0.7 + 0.3 * progress;
            assert_eq!(out.len(), 1);
            assert_eq!(
                out[0].half,
                [sprite.w as f32 * 0.5 * scale, sprite.h as f32 * 0.5 * scale]
            );
            assert_eq!(out[0].color[3], progress);
        }
        note.waiting = false;
        note.age = 21;
        let mut out = Vec::new();
        push_note(&mut out, &note, false, Some(&skin), 1.0, NoteClips(None));
        assert_eq!(out[0].half, [sprite.w as f32 * 0.5, sprite.h as f32 * 0.5]);
        assert_eq!(out[0].color[3], 1.0);
    }

    #[test]
    fn slide_entry_scales_the_whole_plate_and_its_glint() {
        let mut note = synthetic_note();
        note.kind = Kind::Slide.code();
        note.head_kind = Kind::Slide;
        note.local = true;
        note.top = false;
        note.red = true;
        note.gold = false;
        note.slide_variant = 0;
        note.waiting = true;
        note.hold_beat_steps = 20.0;
        let skin = Skin::builtin();
        let plate = skin
            .role_or("wide_big_local", "obj_bigbang_big_red")
            .unwrap();
        for age in [0, 5, 10, 20] {
            note.age = age;
            let mut out = Vec::new();
            push_note(&mut out, &note, false, Some(&skin), 1.0, NoteClips(None));
            let progress = age as f32 / 20.0;
            let scale = 0.7 + 0.3 * progress;
            assert_eq!(out.len(), 2);
            assert_eq!(
                out[0].half,
                [plate.w as f32 * 0.5 * scale, plate.h as f32 * 0.5 * scale]
            );
            assert_eq!(out[0].color[3], progress);
            assert_eq!(out[1].center, out[0].center);
            assert_eq!(out[1].color[3], progress);
        }
    }

    #[test]
    fn hold_and_switch_heads_use_the_same_entry_scale() {
        let mut note = synthetic_note();
        note.waiting = true;
        note.hold_beat_steps = 20.0;
        for kind in [Kind::Tap, Kind::Long, Kind::Slide, Kind::SwitchLong] {
            note.kind = kind.code();
            note.head_kind = kind;
            for age in [0, 5, 10, 20] {
                note.age = age;
                let progress = age as f32 / 20.0;
                assert_eq!(head_scale(&note, 1.0), 0.7 + 0.3 * progress);
            }
        }
        note.kind = Kind::Slide.code();
        note.head_kind = Kind::Slide;
        note.local = true;
        note.top = false;
        note.slide_variant = 1;
        note.age = 20;
        assert_eq!(head_scale(&note, 1.5), 1.0);
        note.slide_variant = 2;
        assert_eq!(head_scale(&note, 1.5), 1.5);
    }

    #[test]
    fn collection_marks_keep_their_own_loop_at_a_switch_boundary() {
        let chart = include_str!("../../../../viewer/tests/fixtures/synthetic.json");
        let mut play = Playback::from_json(chart, Options::default()).unwrap();
        play.advance_to(time_at_frame(play.runtime().note(0).arrival() - 3));
        let mut note = play.scene().notes.remove(0);
        let skin = Skin::builtin();
        for (variant, width) in [(0, 400.), (1, 280.)] {
            note.slide_variant = variant;
            note.waiting = false;
            for (age, pose) in [(4, 2), (5, 1), (10, 0), (15, 2)] {
                note.collection_head = Some(age);
                note.collection_points =
                    vec![((300., 400.), 60), ((310., 440.), 61), ((320., 480.), 62)];
                let mut out = vec![];
                push_collection_marks(&mut out, &note, NoteClips(None), Some(&skin), 1., false);
                assert_eq!(out.len(), 4);
                let size = if variant == 0 { "big" } else { "small" };
                let sprite = skin
                    .role(&format!("collection_wide_{size}_{pose}"))
                    .unwrap();
                assert_eq!(out[0].uv_min[0], sprite.x as f32 / skin.atlas_w as f32);
                assert_eq!(out[0].half[0], width * 0.5);
                assert_eq!(out[1].center, [300., 400.]);
                assert_eq!(out[1].half, [44.; 2]);
                assert_eq!(out[1].rotation_sin, out[2].rotation_sin);
                assert_ne!(out[1].rotation_sin, 0.);
                assert_eq!(out[3].rotation_cos, 1.);
                assert_eq!(out[3].rotation_sin, 0.);
            }
        }
    }

    #[test]
    fn slide_plate_and_two_step_glints_follow_the_playable_variant() {
        let chart = include_str!("../../../../viewer/tests/fixtures/synthetic.json");
        let mut play = Playback::from_json(chart, Options::default()).unwrap();
        play.advance_to(time_at_frame(play.runtime().note(0).arrival() - 3));
        let mut note = play.scene().notes.into_iter().next().unwrap();
        note.kind = Kind::Slide.code();
        note.head_kind = Kind::Slide;
        note.local = true;
        note.top = false;
        note.gold = false;
        note.waiting = false;
        let rect = |x, w, h| Sprite { x, y: 0, w, h };
        let skin = Skin {
            roles: HashMap::from([("slide_sparks".into(), "spark".into())]),
            sprites: HashMap::from([
                ("obj_bigbang_big_red".into(), rect(0, 360, 72)),
                ("obj_bigbang_small_blue".into(), rect(360, 240, 72)),
                ("obj_normal_blue".into(), rect(600, 72, 72)),
                ("spark".into(), rect(0, 640, 144)),
                ("eff_bt_59".into(), rect(800, 92, 30)),
            ]),
            atlas_w: 1024,
            atlas_h: 256,
            has_counter_row: false,
            score_panel: Default::default(),
        };
        let draw = |note: &SceneNote| {
            let mut out = vec![];
            push_note(&mut out, note, false, Some(&skin), 1.0, NoteClips(None));
            out
        };
        for (variant, red, w) in [(0, true, 360.0), (1, false, 240.0)] {
            note.slide_variant = variant;
            note.red = red;
            for (age, pose) in [(0, 0), (1, 0), (2, 1), (119, 59), (120, 0), (2, 1)] {
                note.age = age;
                let out = draw(&note);
                assert_eq!(out.len(), 2);
                assert_eq!(out[0].half, [w * 0.5, 36.0]);
                assert_eq!(out[0].rotation_cos, 1.0);
                assert_eq!(out[1].center, out[0].center);
                assert_eq!(out[0].flags, 1 | super::super::CLAMP_SPRITE_EDGES);
                assert_eq!(out[1].flags, 9 | super::super::CLAMP_SPRITE_EDGES);
                let uv = [
                    ((pose % 10) * 64) as f32 / 1024.0,
                    ((pose / 10) * 24) as f32 / 256.0,
                ];
                assert_eq!(
                    out[1].uv_min,
                    if pose == 59 { [800. / 1024., 0.] } else { uv }
                );
            }
        }
        note.local = false;
        assert_eq!(draw(&note)[0].half, [36.0, 36.0]);
        note.local = true;
        note.kind = Kind::Tap.code();
        note.head_kind = Kind::Tap;
        note.isset = 2;
        assert_eq!(draw(&note).len(), 1);
        assert_eq!(draw(&note)[0].half, [36.0, 36.0]);
    }

    #[test]
    fn chain_belt_tracks_both_heads_and_anchors_the_imported_art() {
        let chart = include_str!("../../../../viewer/tests/fixtures/synthetic.json");
        let mut play = Playback::from_json(
            chart,
            Options {
                mode: Mode::Preview,
                ..Options::default()
            },
        )
        .unwrap();
        play.advance_to(time_at_frame(play.runtime().note(0).arrival() - 3));
        let mut head = play.scene().notes.into_iter().next().unwrap();
        head.kind = Kind::Tap.code();
        head.x = 200.0;
        head.y = 500.0;
        head.red = true;
        head.waiting = true;
        head.age = 10;
        head.hold_beat_steps = 20.0;
        let mut next = head.clone();
        next.age = 5;
        let skin = Skin {
            atlas_w: 64,
            atlas_h: 64,
            has_counter_row: false,
            sprites: [(
                "eff_chain_red".into(),
                Sprite {
                    x: 0,
                    y: 0,
                    w: 16,
                    h: 23,
                },
            )]
            .into(),
            roles: Default::default(),
            score_panel: Default::default(),
        };
        let mut out = Vec::new();
        for distance in [0.0, 35.0, 36.0] {
            next.y = head.y - distance;
            out.clear();
            push_chain_link(&mut out, &head, &next, Some(&skin), false);
            assert_eq!(out.len(), usize::from(distance >= 36.0));
        }
        next.x = head.x + 60.0;
        next.y = head.y - 80.0;
        out.clear();
        push_chain_link(&mut out, &head, &next, Some(&skin), false);
        let belt = &out[0];
        assert_eq!(belt.flags, 9);
        assert_eq!(belt.color[3], 0.125);
        assert_eq!(belt.center, [215.0, 480.0]);
        assert_eq!(belt.half, [8.0, 25.0]);
        // The bottom edge stays at the first note even with directional artwork.
        assert!((belt.rotation_sin + 0.6).abs() < 1e-6);
        assert!((belt.rotation_cos - 0.8).abs() < 1e-6);
    }
}
