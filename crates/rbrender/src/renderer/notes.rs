//! Scene-note instance emission for the wgpu renderer.
//!
//! This module owns the mapping from `rbviewer_core::SceneNote` to textured or fallback note
//! instances. GPU resource creation and background construction stay in the parent renderer.

use rbviewer_core::{scene::Kind, Scene, SceneNote};
use rustc_hash::FxHashMap;

use super::note_animation::NoteClips;
use super::primitives::{
    note_color, push_bound_sprite, push_rect, push_rotated_rect_trig, push_sprite_rotated_uv_atlas,
    push_sprite_rotated_uv_trig_atlas,
};
use super::skin::HotRole;
use super::{Instance, MultiFx, Skin};
use crate::animation::Role;

/// Emit one belt for each logical link, using the active scene's note indices.
pub(super) fn push_chain_links(
    out: &mut Vec<Instance>,
    scene: &Scene,
    surface_srgb: super::ColorSpace,
    skin: Option<&Skin>,
    visible: &FxHashMap<u32, usize>,
    blue_indices: &[usize],
    red_indices: &[usize],
) {
    // The texture queues draw blue at AFP priority 34 and red at 35.
    for indices in [blue_indices, red_indices] {
        for &index in indices {
            let note = &scene.notes[index];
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
    surface_srgb: super::ColorSpace,
) {
    //, /. The belt uses the two integer head
    // positions. It is suppressed below half an orb diameter.
    let dx = next.x - note.x;
    let dy = next.y - note.y;
    let length = (dx * dx + dy * dy).sqrt();
    if length < 36.0 {
        return;
    }
    let (role, rgb) = if note.red {
        (HotRole::ChainLocal, [0.82, 0.03, 0.44])
    } else {
        (HotRole::ChainOpponent, [0.03, 0.61, 0.83])
    };
    let alpha = note.opacity() * next.opacity();
    if alpha <= 0.0 {
        return;
    }
    let tint = note.tint.map(|t| [t[0], t[1], t[2], alpha]);
    let sin = -dx / length;
    let cos = -dy / length;
    if let Some((bound, uv)) = skin.and_then(|sk| sk.hot_uv(role)) {
        // Anchor (3, 2) is bottom centre. The native 46 px image spans the
        // chord. A shorter replacement ends proportionally closer to its owner.
        let ratio = bound.logical_h / 46.0;
        push_sprite_rotated_uv_trig_atlas(
            out,
            note.x + dx * (0.5 * ratio),
            note.y + dy * (0.5 * ratio),
            bound.logical_w,
            length * ratio,
            uv,
            tint.unwrap_or([1.0, 1.0, 1.0, alpha]),
            surface_srgb,
            sin,
            cos,
            true,
            Some(bound),
        );
        if tint.is_some() {
            if let Some(instance) = out.last_mut() {
                instance.flags |= super::LUMA_TINT;
            }
        }
    } else {
        push_rotated_rect_trig(
            out,
            note.x + dx * 0.5,
            note.y + dy * 0.5,
            14.0,
            length,
            6.0,
            tint.unwrap_or([rgb[0], rgb[1], rgb[2], alpha]),
            surface_srgb,
            sin,
            cos,
        );
        if let Some(instance) = out.last_mut() {
            instance.flags |= 8;
        }
    }
}

fn push_textured_note(
    out: &mut Vec<Instance>,
    note: &SceneNote,
    skin: &Skin,
    surface_srgb: super::ColorSpace,
    scale: f32,
) -> bool {
    let (note_x, note_y) = note_position(note);
    // Role side and sprite colour follow the object's chart-side colour identity (`red`), not
    // the local player's side. Reflections retain their colour while crossing the field.
    let alpha = note.opacity();
    let slot = if note.top {
        "note.top"
    } else if note.vertical && note.head_kind == Kind::Tap {
        "note.vo"
    } else {
        "note.tap"
    };
    let params = &skin.style.component(slot)["params"];
    let color = note.tint.map(|[r, g, b, _]| [r, g, b]).or_else(|| {
        super::style::rgb(
            &params[if note.local {
                "tint_local"
            } else {
                "tint_opponent"
            }],
        )
    });
    let [r, g, b] = color.unwrap_or([1.; 3]);
    let tint = [r, g, b, alpha];

    // Opponent slides use the round material. Older atlases can also use it as a fallback.
    let normal_colors = if note.gold {
        [HotRole::GoldLocal, HotRole::GoldOpponent]
    } else if note.top {
        [HotRole::TopLocal, HotRole::TopOpponent]
    } else if note.head_kind == Kind::Slide {
        [HotRole::SlideLocal, HotRole::SlideOpponent]
    } else {
        [HotRole::TapLocal, HotRole::TapOpponent]
    };
    let side_index = usize::from(!note.red);
    let role = if !note.top && note.head_kind == Kind::Tap && note.vertical {
        if note.gold {
            [HotRole::VoGoldLocal, HotRole::VoGoldOpponent][side_index]
        } else {
            [HotRole::VoLocal, HotRole::VoOpponent][side_index]
        }
    } else {
        normal_colors[side_index]
    };
    let resolved = skin
        .hot_uv(role)
        .or_else(|| skin.hot_uv(normal_colors[side_index]));
    let Some((bound, uv)) = resolved else {
        return false;
    };
    let w = bound.logical_w * scale;
    let h = bound.logical_h * scale;
    push_sprite_rotated_uv_atlas(
        out,
        note_x,
        note_y,
        w,
        h,
        uv,
        tint,
        surface_srgb,
        if params["rotate_with_angle"] == false {
            0.
        } else {
            note.body_angle
        },
        false,
        Some(bound),
    );
    if color.is_some() {
        if let Some(instance) = out.last_mut() {
            instance.flags |= super::LUMA_TINT;
        }
    }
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
    surface_srgb: super::ColorSpace,
    scale: f32,
    style: MultiFx,
) {
    if !note.simultaneous_ring && note.switch_rings.is_empty() {
        return;
    }
    let scale = scale * (0.7 + 0.3 * note.entry_alpha());
    let opacity = note.opacity();
    if opacity <= 0.0 {
        return;
    }
    let mut draw = |(x, y), diagonal: bool, alpha: f32| {
        let start = out.len();
        let role = match (style, diagonal, note.red) {
            (MultiFx::Classic, ..) => HotRole::DoujiRingClassic,
            (_, true, true) => HotRole::DoujiRingDiagonalRed,
            (_, true, false) => HotRole::DoujiRingDiagonalBlue,
            _ => HotRole::DoujiRing,
        };
        let ring = skin.and_then(|sk| {
            sk.hot_bound(role)
                .or_else(|| sk.hot_bound(HotRole::DoujiRing))
        });
        if let Some(bound) = ring {
            push_bound_sprite(
                out,
                x,
                y,
                bound.logical_w * scale,
                bound.logical_h * scale,
                bound,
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
        // uses additive blending for all three classic variants.
        if style == MultiFx::Classic && ring.is_none_or(|b| b.additive.is_none()) {
            for instance in &mut out[start..] {
                instance.flags |= 8;
            }
        }
        for instance in &mut out[start..] {
            instance.proj_mode = super::PROJ_PLANAR;
        }
    };
    // passes +0xc0 into. computes cosine.
    if note.simultaneous_ring {
        let head_pos = note_position(note);
        let head_alpha = opacity * note.spatial_visibility_at(head_pos.1);
        if head_alpha > 0.0 {
            let pulse = if style == MultiFx::Classic {
                0.85 + 0.15 * (note.c0 as f32 / 5.0).cos()
            } else {
                1.0
            };
            draw(head_pos, note.diagonal_ring, pulse * head_alpha);
        }
    }
    // passes the switch renderer's alpha directly for each marker.
    for ring in &note.switch_rings {
        let ring_alpha = opacity * note.spatial_visibility_at(ring.position.1);
        if ring_alpha > 0.0 {
            draw(ring.position, ring.diagonal, ring_alpha);
        }
    }
}

/// : the head uses the runtime slide selector before the TOP flag. Switch
/// boundaries use the ordinary marker with full opacity.
pub(super) fn push_collection_marks(
    out: &mut Vec<Instance>,
    note: &SceneNote,
    clips: NoteClips,
    skin: Option<&Skin>,
    object_scale: f32,
    object_scale_base: f32,
    surface_srgb: super::ColorSpace,
) {
    // /: the history marker has its own effect pool and follows the
    // head or SO action point. A partial imported package can replace any one.
    let mut draw = |role, pos: (f32, f32), age: i32, scale, alpha| {
        if clips.sprite(out, role, pos, age, scale, 0.0, alpha) {
            return;
        }
        let Some(sk) = skin else {
            return;
        };
        let (uv, w, h, angle, fallback) = match role {
            Role::CollectionBig | Role::CollectionSmall => {
                let (roles, width) = if role == Role::CollectionBig {
                    (
                        [
                            HotRole::CollectionWideBig2,
                            HotRole::CollectionWideBig1,
                            HotRole::CollectionWideBig0,
                        ],
                        400.0,
                    )
                } else {
                    (
                        [
                            HotRole::CollectionWideSmall2,
                            HotRole::CollectionWideSmall1,
                            HotRole::CollectionWideSmall0,
                        ],
                        280.0,
                    )
                };
                let pose = age.rem_euclid(15) as usize / 5;
                let Some((bound, uv)) = sk.hot_uv(roles[pose]) else {
                    return;
                };
                {
                    let [w, h] = bound.size_or(width, 100.0);
                    (uv, w, h, 0.0, Some(bound))
                }
            }
            _ => {
                let Some((bound, uv)) = sk.hot_uv(HotRole::CollectionRing) else {
                    return;
                };
                let frame = age.rem_euclid(62).min(60) as f32;
                (
                    uv,
                    bound.size_or(88., 88.)[0],
                    bound.size_or(88., 88.)[1],
                    -std::f32::consts::TAU * frame / 61.0,
                    Some(bound),
                )
            }
        };
        push_sprite_rotated_uv_atlas(
            out,
            pos.0,
            pos.1,
            w * scale,
            h * scale,
            uv,
            [1.0, 1.0, 1.0, alpha],
            surface_srgb,
            angle,
            true,
            fallback,
        );
        if let Some(inst) = out.last_mut() {
            inst.proj_mode = super::PROJ_PLANAR;
        }
    };
    if let Some(age) = note.collection_head {
        let head_pos = note_position(note);
        let alpha = note.opacity() * note.spatial_visibility_at(head_pos.1);
        if alpha > 0.0 {
            let role = match note.slide_variant {
                0 => Role::CollectionBig,
                1 => Role::CollectionSmall,
                _ if note.top => Role::CollectionTop,
                _ => Role::Collection,
            };
            draw(
                role,
                head_pos,
                age,
                head_scale(note, object_scale, object_scale_base),
                alpha,
            );
        }
    }
    for &(pos, age) in &note.collection_points {
        let alpha = note.spatial_visibility_at(pos.1);
        if alpha > 0.0 {
            draw(Role::Collection, pos, age, object_scale, alpha);
        }
    }
}

fn head_scale(note: &SceneNote, object_scale: f32, object_scale_base: f32) -> f32 {
    // Caps the requested size of local wide-slide artwork variants 5/6 at the profile's
    // step-0 baseline before multiplying by the actor's entry scale.
    let object_scale =
        if note.is_slide() && note.local && !note.top && matches!(note.slide_variant, 0 | 1) {
            object_scale.min(object_scale_base)
        } else {
            object_scale
        };
    object_scale * (0.7 + 0.3 * note.entry_alpha())
}

pub(super) fn note_position(note: &SceneNote) -> (f32, f32) {
    (note.x, note.y)
}

// : the playable, non-TOP slide selects one of four full-width movies.
// The static plate is horizontal; the additive child changes pose every two steps.
fn draw_slide(
    out: &mut Vec<Instance>,
    note: &SceneNote,
    skin: Option<&Skin>,
    clips: NoteClips,
    scale: f32,
    srgb: super::ColorSpace,
) -> bool {
    let (movie, role, glow_x_scale) = match (note.slide_variant, note.red) {
        (0, true) => (Role::SlideBigRed, HotRole::WideBigLocal, 2.6992188),
        (0, false) => (Role::SlideBigBlue, HotRole::WideBigOpponent, 2.6992188),
        (1, true) => (Role::SlideSmallRed, HotRole::WideSmallLocal, 1.7998047),
        (1, false) => (Role::SlideSmallBlue, HotRole::WideSmallOpponent, 1.7998047),
        _ => return false,
    };
    let (x, y) = note_position(note);
    let alpha = note.opacity();
    if note.tint.is_none() && clips.sprite(out, movie, (x, y), note.age, scale, 0.0, alpha) {
        return true;
    }
    let Some((sk, plate, plate_uv)) = skin.and_then(|sk| {
        let (plate, uv) = sk.hot_uv(role)?;
        Some((sk, plate, uv))
    }) else {
        return false;
    };
    let tint = match note.tint {
        Some(t) => [t[0], t[1], t[2], alpha],
        None => [1.0, 1.0, 1.0, alpha],
    };
    let first = out.len();
    push_sprite_rotated_uv_atlas(
        out,
        x,
        y,
        plate.logical_w * scale,
        plate.logical_h * scale,
        plate_uv,
        tint,
        srgb,
        0.0,
        false,
        Some(plate),
    );
    let pose = note.age.rem_euclid(120) as u32 / 2;
    let glow = sk.slide_spark_uv(pose as usize);
    if let Some((glow_bound, glow_uv)) = glow {
        // : the parent places (46,15) at the head. Inside it, the 92x30
        // bitmap has a zero pivot, so its centre is already at that point.
        let [w, h] = glow_bound.size_or(92., 30.);
        let w = w * glow_x_scale * scale;
        let h = h * 1.3994141 * scale;
        push_sprite_rotated_uv_atlas(
            out,
            x,
            y,
            w,
            h,
            glow_uv,
            tint,
            srgb,
            0.0,
            true,
            Some(glow_bound),
        );
    }
    // Both AFP images clamp independently at the outermost texel.
    let tinted = note.tint.is_some();
    for part in &mut out[first..] {
        if tinted {
            part.flags |= super::LUMA_TINT;
        }
        part.flags |= super::CLAMP_SPRITE_EDGES;
        // Slide plates lie on the track so they foreshorten with perspective.
        part.proj_mode = super::PROJ_PLANAR;
    }
    true
}

pub(super) fn push_note(
    out: &mut Vec<Instance>,
    note: &SceneNote,
    surface_srgb: super::ColorSpace,
    skin: Option<&Skin>,
    scale: f32,
    scale_base: f32,
    clips: NoteClips,
) {
    if note.visibility_alpha.clamp(0.0, 1.0) <= 0.0 || (note.opacity() <= 0.0 && !note.waiting) {
        return;
    }
    // grows source objects over the waiting beat. Reflections
    // enter directly in flight with full scale and opacity.
    let scale = head_scale(note, scale, scale_base);
    if note.is_slide()
        && note.local
        && !note.top
        && draw_slide(out, note, skin, clips, scale, surface_srgb)
    {
        return;
    }
    if note.head_kind == Kind::Slider {
        super::slider::draw(out, note, skin, clips, scale, surface_srgb);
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
    let start = out.len();
    if !skin.is_some_and(|sk| push_textured_note(out, note, sk, surface_srgb, scale)) {
        fallback_head(out, note, scale, surface_srgb);
    }
    // Note heads lie on the tilted track plane so perspective foreshortens them naturally.
    for inst in &mut out[start..] {
        inst.proj_mode = super::PROJ_PLANAR;
    }
}

pub(super) fn fallback_head(
    out: &mut Vec<Instance>,
    note: &SceneNote,
    scale: f32,
    surface_srgb: super::ColorSpace,
) {
    let start = out.len();
    let kind = note.head_kind;
    let alpha = note.opacity();
    let mut color = note_color(kind, note);
    color[3] *= alpha;
    // The exported arcade heads are 72x72 for taps, slides, long notes and switch notes. The
    // slide's wider judgement rectangle is an input rule, so it does not widen the sprite;
    // neither does `isset` — wide notes fly as ordinary round notes in the original game.
    let (w, h, r) = match kind {
        Kind::Long | Kind::Slide | Kind::SwitchLong => (72.0, 72.0, 20.0),
        Kind::Slider | Kind::Tap => (72.0, 72.0, 16.0),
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
    for inst in &mut out[start..] {
        inst.proj_mode = super::PROJ_PLANAR;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::renderer::ColorSpace;
    use crate::renderer::Sprite;
    use rbviewer_core::{time_at_frame, Mode, Options, Playback};

    fn synthetic_note() -> SceneNote {
        let chart = include_str!("../../../../viewer/tests/fixtures/synthetic.json");
        let mut play = Playback::from_json(chart, Options::default()).unwrap();
        let _ = play.advance_to(time_at_frame(play.runtime().note(0).arrival() - 3));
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
            push_note(
                &mut out,
                &note,
                ColorSpace::Linear,
                Some(&skin),
                1.0,
                1.0,
                NoteClips(None),
            );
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
        push_note(
            &mut out,
            &note,
            ColorSpace::Linear,
            Some(&skin),
            1.0,
            1.0,
            NoteClips(None),
        );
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
            push_note(
                &mut out,
                &note,
                ColorSpace::Linear,
                Some(&skin),
                1.0,
                1.0,
                NoteClips(None),
            );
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
                assert_eq!(head_scale(&note, 1.0, 1.0), 0.7 + 0.3 * progress);
            }
        }
        note.kind = Kind::Slide.code();
        note.head_kind = Kind::Slide;
        note.local = true;
        note.top = false;
        note.slide_variant = 1;
        note.age = 20;
        assert_eq!(head_scale(&note, 1.5, 1.0), 1.0);
        assert_eq!(head_scale(&note, 1.5, 4.0 / 3.0), 4.0 / 3.0);
        note.slide_variant = 2;
        assert_eq!(head_scale(&note, 1.5, 1.0), 1.5);
    }

    #[test]
    fn collection_marks_keep_their_own_loop_at_a_switch_boundary() {
        let chart = include_str!("../../../../viewer/tests/fixtures/synthetic.json");
        let mut play = Playback::from_json(chart, Options::default()).unwrap();
        let _ = play.advance_to(time_at_frame(play.runtime().note(0).arrival() - 3));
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
                push_collection_marks(
                    &mut out,
                    &note,
                    NoteClips(None),
                    Some(&skin),
                    1.,
                    1.,
                    ColorSpace::Linear,
                );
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
        let _ = play.advance_to(time_at_frame(play.runtime().note(0).arrival() - 3));
        let mut note = play.scene().notes.into_iter().next().unwrap();
        note.kind = Kind::Slide.code();
        note.head_kind = Kind::Slide;
        note.local = true;
        note.top = false;
        note.gold = false;
        note.waiting = false;
        let rect = |x, w, h| Sprite { x, y: 0, w, h };
        let sprites: FxHashMap<_, _> = [
            ("obj_bigbang_big_red".into(), rect(0, 360, 72)),
            ("obj_bigbang_small_blue".into(), rect(360, 240, 72)),
            ("obj_normal_blue".into(), rect(600, 72, 72)),
            ("spark".into(), rect(0, 640, 144)),
            ("eff_bt_59".into(), rect(800, 92, 30)),
        ]
        .into_iter()
        .collect();
        let skin = Skin {
            roles: [("slide_sparks".into(), *sprites.get("spark").unwrap())]
                .into_iter()
                .collect(),
            sprites,
            atlas_w: 1024,
            atlas_h: 256,
            style: Default::default(),
            fallback: None,
            hot: Default::default(),
        };
        let draw = |note: &SceneNote| {
            let mut out = vec![];
            push_note(
                &mut out,
                note,
                ColorSpace::Linear,
                Some(&skin),
                1.0,
                1.0,
                NoteClips(None),
            );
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
        let _ = play.advance_to(time_at_frame(play.runtime().note(0).arrival() - 3));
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
            style: Default::default(),
            sprites: [(
                "eff_chain_red".into(),
                Sprite {
                    x: 0,
                    y: 0,
                    w: 16,
                    h: 23,
                },
            )]
            .into_iter()
            .collect(),
            roles: Default::default(),
            fallback: None,
            hot: Default::default(),
        };
        let mut out = Vec::new();
        for distance in [0.0, 35.0, 36.0] {
            next.y = head.y - distance;
            out.clear();
            push_chain_link(&mut out, &head, &next, Some(&skin), ColorSpace::Linear);
            assert_eq!(out.len(), usize::from(distance >= 36.0));
        }
        next.x = head.x + 60.0;
        next.y = head.y - 80.0;
        out.clear();
        push_chain_link(&mut out, &head, &next, Some(&skin), ColorSpace::Linear);
        let belt = &out[0];
        assert_eq!(belt.flags, 9);
        assert_eq!(belt.color[3], 0.125);
        assert_eq!(belt.center, [215.0, 480.0]);
        assert_eq!(belt.half, [8.0, 25.0]);
        // The bottom edge stays at the first note even with directional artwork.
        assert!((belt.rotation_sin + 0.6).abs() < 1e-6);
        assert!((belt.rotation_cos - 0.8).abs() < 1e-6);
    }

    #[test]
    fn vo_heads_prefer_vo_roles_and_fall_back_to_gold_or_tap() {
        let skin = Skin::builtin();
        let mut note = synthetic_note();
        note.kind = Kind::Tap.code();
        note.head_kind = Kind::Tap;
        note.top = false;
        note.vertical = true;
        note.gold = false;
        note.red = true;
        note.body_angle = 0.0;

        let check_role = |note: &SceneNote, role: HotRole| {
            let mut out = Vec::new();
            push_note(
                &mut out,
                note,
                ColorSpace::Linear,
                Some(&skin),
                1.0,
                1.0,
                NoteClips(None),
            );
            assert_eq!(out.len(), 1);
            let (_, expected_uv) = skin.hot_uv(role).unwrap();
            assert_eq!(
                out[0].uv_min,
                [expected_uv[0], expected_uv[1]],
                "role {role:?}"
            );
        };
        check_role(&note, HotRole::VoLocal);
        note.gold = true;
        check_role(&note, HotRole::VoGoldLocal);
        note.gold = false;
        note.red = false;
        check_role(&note, HotRole::VoOpponent);
        note.gold = true;
        note.red = true;
        check_role(&note, HotRole::VoGoldLocal);
        // VO only applies to non-TOP Tap heads; FallMode/SwitchLong unaffected.
        note.gold = false;
        note.top = true;
        check_role(&note, HotRole::TopLocal);
        note.top = false;
        note.vertical = false;
        check_role(&note, HotRole::TapLocal);
        note.vertical = true;

        // Legacy partial skin without VO roles falls back to Tap/Gold head roles.
        let partial = Skin {
            sprites: Default::default(),
            roles: [
                (
                    "tap_local".into(),
                    Sprite {
                        x: 16,
                        y: 0,
                        w: 72,
                        h: 72,
                    },
                ),
                (
                    "gold_local".into(),
                    Sprite {
                        x: 100,
                        y: 0,
                        w: 72,
                        h: 72,
                    },
                ),
            ]
            .into_iter()
            .collect(),
            style: Default::default(),
            atlas_w: 256,
            atlas_h: 256,
            fallback: None,
            hot: Default::default(),
        };
        note.top = false;
        note.head_kind = Kind::Tap;
        note.vertical = true;
        note.gold = false;
        note.red = true;
        let mut out = Vec::new();
        push_note(
            &mut out,
            &note,
            ColorSpace::Linear,
            Some(&partial),
            1.0,
            1.0,
            NoteClips(None),
        );
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].uv_min[0], 16.0 / 256.0);

        note.gold = true;
        out.clear();
        push_note(
            &mut out,
            &note,
            ColorSpace::Linear,
            Some(&partial),
            1.0,
            1.0,
            NoteClips(None),
        );
        assert_eq!(out[0].uv_min[0], 100.0 / 256.0);
    }
}
