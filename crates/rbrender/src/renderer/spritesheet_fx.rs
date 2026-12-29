//! Fixed 60 Hz simulation ages sample half-open authored frame intervals. A
//! valid exclusive sheet owns its pool even during blank or expired frames.
use super::primitives::push_sprite_rotated_uv_atlas;
use super::style::{number, projection};
use super::{ColorSpace, Instance, Skin, CLAMP_SPRITE_EDGES, PROJ_SCREEN_ORTHO};
use rbviewer_core::layout::{PLAY_H, PLAY_W};
use serde::Deserialize;
use serde_json::Value;

#[derive(Deserialize)]
struct Key {
    frame: f32,
    scale: Option<f32>,
    alpha: Option<f32>,
}

pub(super) struct Sheet {
    name: String,
    grid: [u32; 2],
    frames: [u32; 2],
    fps: f64,
    duration: Option<u64>,
    repeat: bool,
    exclusive: bool,
    size: Option<[f32; 2]>,
    dpi: f32,
    scale: f32,
    alpha: f32,
    offset: [f32; 2],
    anchor: Option<[f32; 2]>,
    blend: Option<bool>,
    nearest: Option<bool>,
    mode: Option<u32>,
    keys: Vec<Key>,
}

impl Sheet {
    pub fn parse(slot: &str, component: &Value, upper: bool) -> Option<Self> {
        let effect = &component["effect"];
        let params = &component["params"];
        let mut name = slot.replace('.', "_");
        let spec = if let Some(sides) = effect.get("per_side") {
            let side = if upper { "opponent" } else { "local" };
            name.push('_');
            name.push_str(side);
            sides.get(side)?
        } else {
            effect
        };
        let field = |key: &str| {
            params
                .get(key)
                .or_else(|| spec.get(key))
                .unwrap_or(&effect[key])
        };
        let grid: [u32; 2] = serde_json::from_value(field("grid").clone()).ok()?;
        let frames: [u32; 2] = serde_json::from_value(field("frames").clone()).ok()?;
        if frames[0] >= frames[1] || frames[1] > grid[0].checked_mul(grid[1])? {
            return None;
        }
        let mut keys: Vec<Key> =
            serde_json::from_value(field("keyframes").clone()).unwrap_or_default();
        keys.sort_by(|a, b| a.frame.total_cmp(&b.frame));
        let pair = |key| serde_json::from_value::<[f32; 2]>(field(key).clone()).ok();
        Some(Self {
            name,
            grid,
            frames,
            keys,
            scale: number(field("scale")).unwrap_or(1.),
            alpha: number(field("alpha")).unwrap_or(1.),
            fps: field("fps").as_f64().unwrap_or(60.0).clamp(0.1, 480.0),
            duration: field("duration_frames").as_u64(),
            repeat: field("loop").as_bool().unwrap_or(false),
            exclusive: field("exclusive").as_bool().unwrap_or(true),
            size: pair("logical_size"),
            dpi: number(field("dpi_scale"))
                .unwrap_or(1.0)
                .clamp(0.01, 1024.0),
            offset: pair("offset").unwrap_or_default(),
            anchor: pair("anchor"),
            blend: field("blend").as_str().map(|s| s == "add"),
            nearest: field("filter").as_str().map(|s| s == "nearest"),
            mode: projection(field("proj_mode")),
        })
    }

    fn curve(&self, age: f32, channel: impl Fn(&Key) -> Option<f32>) -> f32 {
        let mut last = (0., 1.);
        for key in &self.keys {
            let Some(value) = channel(key) else { continue };
            if key.frame > age {
                return last.1 + (value - last.1) * (age - last.0) / (key.frame - last.0);
            }
            last = (key.frame, value);
        }
        last.1
    }
}

/// Returns true if no lower-priority art should be drawn.
pub(super) fn draw(
    out: &mut Vec<Instance>,
    skin: Option<&Skin>,
    slot: &str,
    upper: bool,
    pos: (f32, f32),
    age: i32,
    projection_default: u32,
) -> bool {
    let Some(skin) = skin else { return false };
    let Some(sheet) = skin.style.sheet(slot, upper) else {
        return false;
    };
    let Some(mut bound) = skin.bound(&sheet.name) else {
        return false;
    };
    let [cols, rows] = sheet.grid;
    if cols > bound.sprite.w || rows > bound.sprite.h {
        return false;
    }
    let [start, end] = sheet.frames;
    let length = end - start;
    let tick = (f64::from(age) * sheet.fps / 60.0).floor() as u64;
    if age < 0
        || sheet.duration.is_some_and(|n| age as u64 >= n)
        || (!sheet.repeat && tick >= u64::from(length))
    {
        return sheet.exclusive;
    }
    let frame = (tick % u64::from(length)) as u32;
    let index = start + frame;
    let [u, v, r, b] = bound.uv();
    // Use fractional cell edges: e.g. a 1024-pixel sheet need not divide by 12.
    let du = (r - u) / cols as f32;
    let dv = (b - v) / rows as f32;
    let x = u + (index % cols) as f32 * du;
    let y = v + (index / cols) as f32 * dv;
    let [mut w, mut h] = sheet.size.unwrap_or([
        bound.sprite.w as f32 / cols as f32 / sheet.dpi,
        bound.sprite.h as f32 / rows as f32 / sheet.dpi,
    ]);
    let scale = (sheet.scale * sheet.curve(frame as f32, |k| k.scale)).clamp(0., 20.);
    let alpha = (sheet.alpha * sheet.curve(frame as f32, |k| k.alpha)).clamp(0., 1.);
    w *= scale;
    h *= scale;
    if w <= 0. || h <= 0. || alpha <= 0. {
        return sheet.exclusive;
    }
    bound.additive = sheet.blend.or(bound.additive);
    bound.nearest = sheet.nearest.or(bound.nearest);
    bound.anchor = sheet.anchor.unwrap_or(bound.anchor);
    let mode = sheet.mode.unwrap_or(projection_default);
    let mut px = pos.0 + sheet.offset[0];
    let mut py = pos.1 + sheet.offset[1];
    if mode == PROJ_SCREEN_ORTHO {
        px /= PLAY_W;
        py /= PLAY_H;
        w /= PLAY_W;
        h /= PLAY_H;
    }
    push_sprite_rotated_uv_atlas(
        out,
        px,
        py,
        w,
        h,
        [x, y, x + du, y + dv],
        [1., 1., 1., alpha],
        ColorSpace::Linear,
        0.,
        false,
        Some(&bound),
    );
    if let Some(quad) = out.last_mut() {
        quad.flags |= CLAMP_SPRITE_EDGES;
        quad.proj_mode = mode;
    }
    sheet.exclusive
}
