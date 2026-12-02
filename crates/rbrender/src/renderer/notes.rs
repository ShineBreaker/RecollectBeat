//! Scene-note instance emission for the wgpu renderer.
//!
//! This module owns the mapping from `rbviewer_core::SceneNote` to textured or fallback note
//! instances. GPU resource creation and background construction stay in the parent renderer.

use std::collections::HashMap;

use rbviewer_core::{scene::Kind, Scene, SceneNote};

use super::primitives::{
    colour_name, note_color, push_rect, push_rotated_rect, push_sprite, push_sprite_rotated,
    side_name,
};
use super::{Instance, MultiFx, Skin, Sprite};

pub(super) fn push_chain_links(
    out: &mut Vec<Instance>,
    scene: &Scene,
    surface_srgb: bool,
    skin: Option<&Skin>,
    positions: &HashMap<u32, ((f32, f32), bool, bool)>,
) {
    for note in &scene.notes {
        let Some(next_index) = note.chain_next_index() else {
            continue;
        };
        if next_index <= note.index {
            continue;
        }
        let Some(&((next_x, next_y), next_local, next_top)) = positions.get(&next_index) else {
            continue;
        };
        if next_local != note.local || next_top != note.top {
            continue;
        }
        let (note_x, note_y) = note_position(note);
        let dx = next_x - note_x;
        let dy = next_y - note_y;
        let length = (dx.hypot(dy) - 72.0).max(10.0);
        let color = {
            let mut color = note_color(Kind::Slide, note.top, note.red);
            color[3] = if note.red { 0.68 } else { 0.42 };
            color
        };
        let rotation = dx.atan2(dy);
        if let Some((sprite, atlas_w, atlas_h)) = skin.and_then(|skin| {
            let role = if note.red {
                "chain_local"
            } else {
                "chain_opponent"
            };
            skin.role(role)
                .map(|sprite| (sprite, skin.atlas_w, skin.atlas_h))
        }) {
            push_sprite_rotated(
                out,
                (note_x + next_x) * 0.5,
                (note_y + next_y) * 0.5,
                sprite.w as f32,
                length,
                sprite,
                atlas_w,
                atlas_h,
                [1.0, 1.0, 1.0, if note.red { 0.68 } else { 0.42 }],
                surface_srgb,
                rotation,
            );
        } else {
            push_rotated_rect(
                out,
                (note_x + next_x) * 0.5,
                (note_y + next_y) * 0.5,
                14.0,
                length,
                6.0,
                color,
                surface_srgb,
                rotation,
            );
        }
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
    // the local player's side: reflections keep their own half's colour while crossing the
    // other half, and in dual play bottom objects are red, top objects blue.
    let side = side_name(note.red);
    let colour = colour_name(note.red);
    let alpha = if note.waiting { 0.72 } else { 1.0 };
    let tint = [1.0, 1.0, 1.0, alpha];

    match note.semantic_kind() {
        Some(Kind::Tap | Kind::Slide) => {
            // `isset` is the arcade's wide-note judgement width, not a sprite selector: in the
            // original footage the wide ("bigbang") tap/slide objects fly as ordinary round
            // notes. The `obj_bigbang_*` capsules only show up as the hit effect of a struck
            // wide note, never as an object in flight.
            let (role, fallback) = if note.gold {
                (format!("gold_{side}"), format!("obj_gold_{colour}"))
            } else if note.top {
                (format!("top_{side}"), format!("obj_top_{colour}"))
            } else if note.is_slide() {
                (format!("slide_{side}"), format!("obj_normal_{colour}"))
            } else {
                (format!("tap_{side}"), format!("obj_normal_{colour}"))
            };
            let Some(sprite) = skin.role_or(&role, &fallback) else {
                return false;
            };
            let w = sprite.w as f32 * scale;
            let h = sprite.h as f32 * scale;
            if note.top {
                // The triangle inside the sprite is the flight-direction marker: the original
                // rotates it towards the target (the round shell is rotation-invariant, so
                // spinning the whole sprite is the same visual). `body_angle` is the final
                // segment's orientation with the sprite's +Y axis pointing down-field.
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
                );
            } else {
                push_sprite(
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
                );
            }
            true
        }
        Some(Kind::Long | Kind::SwitchLong) => {
            let is_switch = note.is_switch_long();
            let (head_role, head_fallback) = if is_switch {
                let (role, fallback) = if note.switch_on {
                    ("switch_head_on", "swich_on")
                } else {
                    ("switch_head_off", "swich_off_00")
                };
                (role.to_string(), fallback.to_string())
            } else if note.top {
                (
                    format!("long_head_top_{side}"),
                    format!("long_head_top_{colour}"),
                )
            } else {
                (format!("long_head_{side}"), format!("long_head_{colour}"))
            };
            let (body_role, body_fallback) = if is_switch {
                let (role, fallback) = if note.switch_on {
                    ("switch_body_on", "swich_long_body_on")
                } else {
                    ("switch_body_off", "swich_long_body_off")
                };
                (role.to_string(), fallback.to_string())
            } else if note.top {
                ("long_body_top".to_string(), "long_body_top".to_string())
            } else {
                (format!("long_body_{side}"), format!("long_body_{colour}"))
            };
            let (tail_role, tail_fallback, tail_bg_role, tail_bg_fallback) = if is_switch {
                if note.top {
                    (
                        "switch_tail_top".to_string(),
                        "long_tail_switch".to_string(),
                        "switch_tail_bg_top".to_string(),
                        "long_tail_bg_switch".to_string(),
                    )
                } else {
                    (
                        format!("switch_tail_{side}"),
                        "long_tail_switch".to_string(),
                        format!("switch_tail_bg_{side}"),
                        "long_tail_bg_switch".to_string(),
                    )
                }
            } else if note.top {
                (
                    "long_tail_top".to_string(),
                    "long_tail_top".to_string(),
                    "long_tail_bg_top".to_string(),
                    "long_tail_bg_top".to_string(),
                )
            } else {
                (
                    format!("long_tail_{side}"),
                    format!("long_tail_{colour}"),
                    format!("long_tail_bg_{side}"),
                    format!("long_tail_bg_{colour}"),
                )
            };

            let Some(head) = skin.role_or(&head_role, &head_fallback) else {
                return false;
            };
            let body = skin.role_or(&body_role, &body_fallback);
            let tail = skin.role_or(&tail_role, &tail_fallback);
            let tail_bg = skin.role_or(&tail_bg_role, &tail_bg_fallback);
            if is_switch {
                // The body routine also draws the tail-end treatment: a semicircle cap when
                // the final segment is on, the boundary circle otherwise.
                push_switch_body(out, note, skin, surface_srgb, scale);
            } else if let Some(body) = body {
                push_body_sprite(out, note, body, skin, surface_srgb, body_alpha(note), scale);
                push_tail_end(out, note, tail, tail_bg, skin, surface_srgb, scale);
            }
            // Every long hold carries a semicircle cap at its head end too, underneath the
            // head sprite: the body sprite (92 px) is wider than the head circle (72 px), so
            // the body's leading edge would otherwise show square corners. The cap is scaled
            // to the body width and rotated PI past the chord angle — the sprite's dome
            // points up at rotation zero, and the chord angle already aligns sprite-up with
            // the tail-to-head direction, so the extra half turn faces the dome forward,
            // out of the body, exactly like the tail cap faces backwards at the other end.
            if note.body_visible_px > 1.0 {
                let (_, angle) = body_chord(note, (note_x, note_y));
                let tint = [1.0, 1.0, 1.0, body_alpha(note)];
                for cap in [tail_bg, tail].into_iter().flatten() {
                    let cap_scale = 92.0 * scale / cap.w as f32;
                    push_sprite_rotated(
                        out,
                        note_x,
                        note_y,
                        cap.w as f32 * cap_scale,
                        cap.h as f32 * cap_scale,
                        cap,
                        skin.atlas_w,
                        skin.atlas_h,
                        tint,
                        surface_srgb,
                        angle + std::f32::consts::PI,
                    );
                }
            }
            // Long-note heads carry a directional lower arc.  The atlas stores that arc in
            // local +Y, alongside the body texture, so the head must use the same chord angle
            // as the body.  Leaving it axis-aligned makes diagonal holds look detached and
            // changes which side of the head the arc is drawn on.
            if note.is_long() && note.isset == 0 {
                let (_, angle) = body_chord(note, (note_x, note_y));
                push_sprite_rotated(
                    out,
                    note_x,
                    note_y,
                    head.w as f32 * scale,
                    head.h as f32 * scale,
                    head,
                    skin.atlas_w,
                    skin.atlas_h,
                    tint,
                    surface_srgb,
                    angle,
                );
            } else {
                push_sprite(
                    out,
                    note_x,
                    note_y,
                    head.w as f32 * scale,
                    head.h as f32 * scale,
                    head,
                    skin.atlas_w,
                    skin.atlas_h,
                    tint,
                    surface_srgb,
                );
            }
            true
        }
        None => false,
    }
}

/// Simultaneous-hit ring overlay (同時押しエフェクト) for one object. With a skin the arcade
/// ring sprites draw at their native size scaled by the object-size factor: スタンダード is the
/// flat gold ring, クラシック the radiating flare ring (exported with luminance-as-alpha). The
/// geometry fallback fakes the ring with a translucent gold halo disc; classic adds a second,
/// larger and dimmer halo standing in for the flare.
fn push_douji_ring(
    out: &mut Vec<Instance>,
    note: &SceneNote,
    skin: Option<&Skin>,
    surface_srgb: bool,
    scale: f32,
    simul: Option<MultiFx>,
) {
    let Some(style) = simul else { return };
    let (x, y) = note_position(note);
    if let Some(skin) = skin {
        let role = if style == MultiFx::Classic {
            "douji_ring_classic"
        } else {
            "douji_ring"
        };
        let fallback = if style == MultiFx::Classic {
            "eff_douji_classic"
        } else {
            "eff_douji_normal"
        };
        if let Some(sprite) = skin.role_or(role, fallback) {
            push_sprite(
                out,
                x,
                y,
                sprite.w as f32 * scale,
                sprite.h as f32 * scale,
                sprite,
                skin.atlas_w,
                skin.atlas_h,
                [1.0, 1.0, 1.0, if note.waiting { 0.72 } else { 1.0 }],
                surface_srgb,
            );
            return;
        }
    }
    let head = 72.0 * scale * if note.top { 0.88 } else { 1.0 };
    if style == MultiFx::Classic {
        push_rect(
            out,
            x,
            y,
            head * 1.75,
            head * 1.75,
            head * 0.88,
            [1.0, 0.9, 0.45, 0.14],
            surface_srgb,
        );
    }
    push_rect(
        out,
        x,
        y,
        head * 1.32,
        head * 1.32,
        head * 0.66,
        [1.0, 0.82, 0.25, 0.34],
        surface_srgb,
    );
}

fn body_axis(note: &SceneNote) -> (f32, f32) {
    (note.body_angle.sin(), note.body_angle.cos())
}

pub(super) fn note_position(note: &SceneNote) -> (f32, f32) {
    if note.accelerated && !note.waiting {
        let extra = note.route_speed * 0.75;
        (
            note.x + note.body_angle.sin() * extra,
            note.y + note.body_angle.cos() * extra,
        )
    } else {
        (note.x, note.y)
    }
}

/// The body chord: unit vector pointing from the tail end to the head and its angle, falling
/// back to the head-segment direction when the tail has not separated yet.
fn body_chord(note: &SceneNote, head: (f32, f32)) -> ((f32, f32), f32) {
    if let Some((tx, ty)) = note.tail_pos {
        let dx = head.0 - tx;
        let dy = head.1 - ty;
        let len = dx.hypot(dy);
        if len > 0.5 {
            let ux = dx / len;
            let uy = dy / len;
            return ((ux, uy), ux.atan2(uy));
        }
    }
    let (dx, dy) = body_axis(note);
    ((dx, dy), note.body_angle)
}

/// Tail-end cap sprites, attached at the body's *clamped* tail end: when the trail gap is
/// longer than the one-beat body window the cap must sit at the body quad's end, not at the
/// raw trail position, otherwise it detaches and floats as a phantom object.
fn clamped_tail_end(note: &SceneNote, head: (f32, f32)) -> Option<(f32, f32)> {
    let (tx, ty) = note.tail_pos?;
    let dx = head.0 - tx;
    let dy = head.1 - ty;
    let len = dx.hypot(dy);
    if len <= 0.5 {
        return None;
    }
    let width = len.min(note.body_visible_px);
    Some((head.0 - dx / len * width, head.1 - dy / len * width))
}

fn push_tail_end(
    out: &mut Vec<Instance>,
    note: &SceneNote,
    tail: Option<&Sprite>,
    tail_bg: Option<&Sprite>,
    skin: &Skin,
    surface_srgb: bool,
    scale: f32,
) {
    let Some(tail) = tail else { return };
    if note.body_visible_px <= 1.0 {
        return;
    }
    let (note_x, note_y) = note_position(note);
    let Some((tx, ty)) = clamped_tail_end(note, (note_x, note_y)) else {
        return;
    };
    let (_, angle) = body_chord(note, (note_x, note_y));
    if let Some(tail_bg) = tail_bg {
        push_sprite_rotated(
            out,
            tx,
            ty,
            tail_bg.w as f32 * scale,
            tail_bg.h as f32 * scale,
            tail_bg,
            skin.atlas_w,
            skin.atlas_h,
            [1.0, 1.0, 1.0, body_alpha(note)],
            surface_srgb,
            angle,
        );
    }
    push_sprite_rotated(
        out,
        tx,
        ty,
        tail.w as f32 * scale,
        tail.h as f32 * scale,
        tail,
        skin.atlas_w,
        skin.atlas_h,
        [1.0, 1.0, 1.0, body_alpha(note)],
        surface_srgb,
        angle,
    );
}

fn push_body_sprite(
    out: &mut Vec<Instance>,
    note: &SceneNote,
    sprite: &Sprite,
    skin: &Skin,
    surface_srgb: bool,
    alpha: f32,
    scale: f32,
) {
    if note.body_visible_px <= 1.0 {
        return;
    }
    let (note_x, note_y) = note_position(note);
    let ((ux, uy), angle) = body_chord(note, (note_x, note_y));
    let Some((tx, ty)) = clamped_tail_end(note, (note_x, note_y)) else {
        return;
    };
    // The quad spans the chord from the tail end to the head: it grows out of the entry point
    // while the object flies and retracts towards the head during the hold.
    let width = ((note_x - tx).hypot(note_y - ty)).min(note.body_visible_px);
    if width <= 1.0 {
        return;
    }
    push_sprite_rotated(
        out,
        (note_x + tx) * 0.5,
        (note_y + ty) * 0.5,
        sprite.w as f32 * scale,
        width,
        sprite,
        skin.atlas_w,
        skin.atlas_h,
        [1.0, 1.0, 1.0, alpha],
        surface_srgb,
        angle,
    );
    let _ = (ux, uy);
}

/// Draw a straight body piece between two screen points, rotated onto the piece's direction.
/// The striped body textures are uniform along their long axis, so stretching keeps the
/// stripes intact no matter how long the piece is. Only the across-track width follows the
/// object-size factor; the length is a time measure.
#[allow(clippy::too_many_arguments)]
fn push_body_piece(
    out: &mut Vec<Instance>,
    from: (f32, f32),
    to: (f32, f32),
    sprite: &Sprite,
    skin: &Skin,
    surface_srgb: bool,
    alpha: f32,
    scale: f32,
) {
    let dx = to.0 - from.0;
    let dy = to.1 - from.1;
    let length = dx.hypot(dy);
    if length <= 1.0 {
        return;
    }
    push_sprite_rotated(
        out,
        (from.0 + to.0) * 0.5,
        (from.1 + to.1) * 0.5,
        sprite.w as f32 * scale,
        length,
        sprite,
        skin.atlas_w,
        skin.atlas_h,
        [1.0, 1.0, 1.0, alpha],
        surface_srgb,
        dx.atan2(dy),
    );
}

/// Switch-long body: the head plus the milestone chain along its own trail. Segments between
/// consecutive chain positions alternate on/off starting from on at the head; each segment is
/// its own rotated quad, so the purple off parts show exactly where the arcade shows them and
/// the body can bend through sway points. Every visible boundary circle is drawn on top of
/// its joint: the circle at switch point `i` displays the state of the segment it enters —
/// off (X) for even indices, on for odd ones. Circles still pinned at the entry overlap the
/// leading circle and are skipped.
///
/// The last milestone is the tail end. When the final segment is on (an odd number of switch
/// points, so the player is still holding when the note ends) the tail needs no release
/// marker: the arcade draws the yellow semicircle cap there instead of a boundary circle.
/// When the final segment is off the tail end is a re-press moment and keeps its on circle.
fn push_switch_body(
    out: &mut Vec<Instance>,
    note: &SceneNote,
    skin: &Skin,
    surface_srgb: bool,
    scale: f32,
) {
    let Some(on) = skin
        .role("switch_body_on")
        .or_else(|| skin.sprites.get("swich_long_body_on"))
    else {
        return;
    };
    let Some(off) = skin
        .role("switch_body_off")
        .or_else(|| skin.sprites.get("swich_long_body_off"))
    else {
        return;
    };
    let Some(on_circle) = skin
        .role("switch_head_on")
        .or_else(|| skin.sprites.get("swich_on"))
    else {
        return;
    };
    let Some(off_circle) = skin
        .role("switch_head_off")
        .or_else(|| skin.sprites.get("swich_off_00"))
    else {
        return;
    };
    let alpha = body_alpha(note);
    let head = note_position(note);
    let mut chain: Vec<(f32, f32)> = vec![head];
    chain.extend(note.switch_chain.iter().copied());
    // The gold/purple stripes are structural and present from the moment the body exists;
    // alpha carries the judgement state. Unjudged segments draw translucent, a kept action
    // lights them up, and the lighting cascades: a failed re-press means the player was not
    // holding at all, so every later release is failed as well and the rest of the body
    // never lights. (User-verified arcade behaviour, 2026-11-27.)
    let mut lit = note.head_kept;
    let mut piece_alphas: Vec<f32> = Vec::new();
    for i in 0..chain.len().saturating_sub(1) {
        let state = if i == 0 {
            lit
        } else {
            match note.switch_point_kept.get(i - 1).copied().flatten() {
                Some(true) => {
                    lit = Some(true);
                    lit
                }
                Some(false) => {
                    lit = Some(false);
                    lit
                }
                None => lit,
            }
        };
        let factor = match state {
            Some(true) => 1.0,
            Some(false) => 0.31,
            None => 0.57,
        };
        piece_alphas.push(alpha * factor);
    }
    for (i, pair) in chain.windows(2).enumerate() {
        let sprite = if i.is_multiple_of(2) { on } else { off };
        push_body_piece(
            out,
            pair[0],
            pair[1],
            sprite,
            skin,
            surface_srgb,
            piece_alphas.get(i).copied().unwrap_or(alpha),
            scale,
        );
    }
    let tail_index = note.switch_marks.len().saturating_sub(1);
    let on_final = !note.switch_points.is_empty() && note.switch_points.len() % 2 == 1;
    if on_final {
        let tail_alpha = piece_alphas.last().copied().unwrap_or(alpha);
        push_switch_tail_cap(out, note, head, skin, surface_srgb, tail_alpha, scale);
    }
    let head_tint = if note.waiting { 0.72 } else { 1.0 };
    let mut last_drawn: Option<(f32, f32)> = None;
    for (i, mark) in note.switch_marks.iter().enumerate() {
        // The on-final tail end carries the semicircle cap instead of a circle.
        if on_final && i == tail_index {
            continue;
        }
        let Some((mx, my)) = mark else { continue };
        // Unspawned points sit exactly on the leading entry-clamped circle; draw only the
        // first circle of a coincident run. The head sprite is drawn after this body, so a
        // circle overlapping the head hides underneath and needs no skip of its own.
        if let Some((px, py)) = last_drawn {
            if (px - mx).hypot(py - my) <= 1.0 {
                continue;
            }
        }
        last_drawn = Some((*mx, *my));
        let sprite = if i.is_multiple_of(2) {
            off_circle
        } else {
            on_circle
        };
        push_sprite(
            out,
            *mx,
            *my,
            sprite.w as f32 * scale,
            sprite.h as f32 * scale,
            sprite,
            skin.atlas_w,
            skin.atlas_h,
            [1.0, 1.0, 1.0, head_tint],
            surface_srgb,
        );
    }
}

/// The semicircle cap closing an on-final switch-long body: the same `long_tail_switch` sprite
/// pair the arcade draws at the tail end of a held switch note, rotated onto the final
/// segment's direction. The tail end of a switch long is the last milestone, which coincides
/// with the body's clamped tail end.
fn push_switch_tail_cap(
    out: &mut Vec<Instance>,
    note: &SceneNote,
    head: (f32, f32),
    skin: &Skin,
    surface_srgb: bool,
    alpha: f32,
    scale: f32,
) {
    if note.body_visible_px <= 1.0 {
        return;
    }
    let Some(&(tx, ty)) = note.switch_chain.last() else {
        return;
    };
    let tail_role = if note.top {
        "switch_tail_top"
    } else if note.red {
        "switch_tail_local"
    } else {
        "switch_tail_opponent"
    };
    let bg_role = if note.top {
        "switch_tail_bg_top"
    } else if note.red {
        "switch_tail_bg_local"
    } else {
        "switch_tail_bg_opponent"
    };
    let tail = skin
        .role(tail_role)
        .or_else(|| skin.sprites.get("long_tail_switch"));
    let tail_bg = skin
        .role(bg_role)
        .or_else(|| skin.sprites.get("long_tail_bg_switch"));
    // The cap dome faces out of the body, along the final segment direction (previous
    // milestone towards the tail). The rotation that faces the dome along a direction
    // (dx, dy) is atan2(-dx, -dy): sprite-up (0, -1) maps to (-sin, -cos) in the shader's
    // rotation matrix, so the plain direction atan2 would face the dome back into the
    // body. Falls back to the overall chord when the milestones have not separated yet;
    // the chord points tail-to-head, which already is the correct tail-cap angle.
    let angle = if note.switch_chain.len() >= 2 {
        let &(px, py) = &note.switch_chain[note.switch_chain.len() - 2];
        let dx = tx - px;
        let dy = ty - py;
        if dx.hypot(dy) > 1.0 {
            (-dx).atan2(-dy)
        } else {
            body_chord(note, head).1
        }
    } else {
        body_chord(note, head).1
    };
    let tint = [1.0, 1.0, 1.0, alpha];
    if let Some(bg) = tail_bg {
        push_sprite_rotated(
            out,
            tx,
            ty,
            bg.w as f32 * scale,
            bg.h as f32 * scale,
            bg,
            skin.atlas_w,
            skin.atlas_h,
            tint,
            surface_srgb,
            angle,
        );
    }
    if let Some(cap) = tail {
        push_sprite_rotated(
            out,
            tx,
            ty,
            cap.w as f32 * scale,
            cap.h as f32 * scale,
            cap,
            skin.atlas_w,
            skin.atlas_h,
            tint,
            surface_srgb,
            angle,
        );
    }
}

fn body_alpha(note: &SceneNote) -> f32 {
    if note.waiting {
        0.72
    } else if note.body_failed {
        0.42
    } else {
        0.96
    }
}

pub(super) fn push_note(
    out: &mut Vec<Instance>,
    note: &SceneNote,
    surface_srgb: bool,
    skin: Option<&Skin>,
    scale: f32,
    simul: Option<MultiFx>,
) {
    let mut textured = false;
    if let Some(skin) = skin {
        textured = push_textured_note(out, note, skin, surface_srgb, scale);
    }
    if textured {
        push_douji_ring(out, note, skin, surface_srgb, scale, simul);
        return;
    }

    let Some(kind) = note.semantic_kind() else {
        return;
    };
    let mut color = note_color(kind, note.top, note.red);
    if note.waiting {
        color[3] *= 0.72;
    }
    if note.body_steps > 0 && note.body_visible_px > 1.0 {
        let mut body = color;
        body[0] *= 0.62;
        body[1] *= 0.62;
        body[2] *= 0.62;
        body[3] *= 0.42;
        // The body width follows the object size; the length is a time measure and never scales.
        let width = 92.0 * scale;
        let (note_x, note_y) = note_position(note);
        // The body's head end is capped underneath the head circle, like the skin sprites.
        push_rect(
            out,
            note_x,
            note_y,
            width,
            width,
            width / 2.0,
            [color[0], color[1], color[2], body_alpha(note) * 0.62],
            surface_srgb,
        );
        if note.is_switch_long() {
            // Geometric twin of `push_switch_body`: alternating segments along the milestone
            // chain, boundary circles as solid dots at the visible joints. An on-final tail
            // end drops its dot and closes the last segment with a rounded cap instead. The
            // alpha cascade mirrors the textured path: unjudged translucent, kept lit,
            // failed dark.
            let on_final = !note.switch_points.is_empty() && note.switch_points.len() % 2 == 1;
            let tail_index = note.switch_marks.len().saturating_sub(1);
            let mut chain: Vec<(f32, f32)> = vec![(note_x, note_y)];
            chain.extend(note.switch_chain.iter().copied());
            let mut lit = note.head_kept;
            for (i, pair) in chain.windows(2).enumerate() {
                let dx = pair[1].0 - pair[0].0;
                let dy = pair[1].1 - pair[0].1;
                let length = dx.hypot(dy);
                if length <= 1.0 {
                    continue;
                }
                if i >= 1 {
                    if let Some(kept) = note.switch_point_kept.get(i - 1).copied().flatten() {
                        lit = Some(kept);
                    }
                }
                let factor = match lit {
                    Some(true) => 1.0,
                    Some(false) => 0.31,
                    None => 0.57,
                };
                let mut segment = body;
                if !i.is_multiple_of(2) {
                    segment[0] *= 0.58;
                    segment[1] *= 0.58;
                    segment[2] *= 0.58;
                }
                segment[3] = body_alpha(note) * factor;
                let cap = if on_final && i + 2 == chain.len() {
                    width / 2.0
                } else {
                    10.0
                };
                push_rotated_rect(
                    out,
                    (pair[0].0 + pair[1].0) * 0.5,
                    (pair[0].1 + pair[1].1) * 0.5,
                    width,
                    length,
                    cap,
                    segment,
                    surface_srgb,
                    dx.atan2(dy),
                );
            }
            let mut last_drawn: Option<(f32, f32)> = None;
            for (i, mark) in note.switch_marks.iter().enumerate() {
                if on_final && i == tail_index {
                    continue;
                }
                let Some(mark) = mark else { continue };
                if let Some((px, py)) = last_drawn {
                    if (px - mark.0).hypot(py - mark.1) <= 1.0 {
                        continue;
                    }
                }
                last_drawn = Some(*mark);
                push_rect(
                    out,
                    mark.0,
                    mark.1,
                    56.0 * scale,
                    56.0 * scale,
                    28.0 * scale,
                    [color[0], color[1], color[2], body_alpha(note)],
                    surface_srgb,
                );
            }
        } else if let Some((tx, ty)) = clamped_tail_end(note, (note_x, note_y)) {
            let dx = note_x - tx;
            let dy = note_y - ty;
            let length = dx.hypot(dy);
            if length > 1.0 {
                push_rotated_rect(
                    out,
                    (note_x + tx) * 0.5,
                    (note_y + ty) * 0.5,
                    width,
                    length,
                    10.0,
                    body,
                    surface_srgb,
                    dx.atan2(dy),
                );
                push_rotated_rect(
                    out,
                    tx,
                    ty,
                    64.0 * scale,
                    32.0 * scale,
                    14.0 * scale,
                    [
                        body[0] * 0.86,
                        body[1] * 0.86,
                        body[2] * 0.86,
                        body_alpha(note),
                    ],
                    surface_srgb,
                    dx.atan2(dy),
                );
            }
        }
    }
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
    let core = if note.gold {
        [1.0, 0.82, 0.18, 0.95]
    } else {
        [1.0, 1.0, 1.0, if note.red { 0.55 } else { 0.18 }]
    };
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
    push_douji_ring(out, note, None, surface_srgb, scale, simul);
}
