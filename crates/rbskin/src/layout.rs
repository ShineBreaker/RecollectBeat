//! Logical (dp / CSS pixel) geometry for both skin hosts. No frame or platform state.
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

type Rect = [f64; 4];
type Point = [f64; 2];

#[derive(Deserialize)]
struct Scene {
    safe: Rect,
    playfield: Option<Rect>,
    widgets: Vec<Widget>,
    snap_id: Option<String>,
    grid: Option<u8>,
}

#[derive(Deserialize)]
struct Widget {
    #[serde(rename = "type")]
    kind: String,
    instance_id: Option<String>,
    base: Option<Rect>,
    anchor_space: Option<String>,
    anchor: Option<String>,
    origin: Option<String>,
    #[serde(default)]
    offset: Point,
    offset_unit: Option<String>,
    size: Option<Point>,
    size_unit: Option<String>,
    min_size_dp: Option<Point>,
    scale: Option<Point>,
    #[serde(default)]
    rotation_deg: f64,
    alpha: Option<f64>,
    visible: Option<bool>,
    #[serde(default)]
    locked: bool,
    #[serde(default)]
    z_index: i32,
}

#[derive(Serialize)]
struct Placement<'a> {
    instance_id: &'a str,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    rotation_deg: f64,
    visible: bool,
    alpha: f64,
    z_index: i32,
    guide_x: Option<f64>,
    guide_y: Option<f64>,
}

fn anchor(name: Option<&str>) -> Result<Point, String> {
    match name.unwrap_or("top_left") {
        "top_left" => Ok([0., 0.]),
        "top_center" => Ok([0.5, 0.]),
        "top_right" => Ok([1., 0.]),
        "center_left" => Ok([0., 0.5]),
        "center" | "center_center" => Ok([0.5, 0.5]),
        "center_right" => Ok([1., 0.5]),
        "bottom_left" => Ok([0., 1.]),
        "bottom_center" => Ok([0.5, 1.]),
        "bottom_right" => Ok([1., 1.]),
        other => Err(format!("unknown layout anchor: {other}")),
    }
}

fn valid_rect(rect: Rect) -> bool {
    rect[2] > 0. && rect[3] > 0. && rect.iter().all(|n| n.abs() <= 100_000.)
}

fn minimum(kind: &str) -> Option<Point> {
    match kind {
        "song_grid" => Some([160., 120.]),
        // Both Select variants embed the DECIDE control inside this panel.
        "detail_panel" => Some([220., 112.]),
        "command_bar" | "difficulty_rail" => Some([200., 36.]),
        "tab_panel" => Some([160., 36.]),
        "action_buttons" => Some([120., 40.]),
        "controls_bar" | "settings_button" | "decide_action" => Some([48., 36.]),
        _ => None,
    }
}

fn place<'a>(item: &'a Widget, scene: &Scene) -> Result<Placement<'a>, String> {
    let field = item.anchor_space.as_deref() == Some("playfield");
    let safe = scene.safe;
    let space = if field {
        scene.playfield.unwrap_or(safe)
    } else {
        safe
    };
    let base = item.base.unwrap_or([space[0], space[1], 48., 48.]);
    if !valid_rect(base) {
        return Err("invalid layout base".into());
    }
    let a = anchor(item.anchor.as_deref())?;
    let o = anchor(item.origin.as_deref())?;
    let guard = minimum(&item.kind);
    let mut size = [0.; 2];
    let mut pos = [0.; 2];
    for i in 0..2 {
        let unit = |name: Option<&str>| match name {
            Some("fraction_of_safe") => safe[i + 2],
            Some("dp") => 1.,
            _ if field => space[i + 2] / [768., 1360.][i],
            _ => 1.,
        };
        let raw = item
            .size
            .map_or(base[i + 2], |v| v[i] * unit(item.size_unit.as_deref()));
        let min = guard.unwrap_or([1.; 2])[i].max(item.min_size_dp.unwrap_or([1.; 2])[i]);
        let max = if guard.is_some() {
            safe[i + 2]
        } else {
            safe[i + 2] * 4.
        };
        size[i] = (raw * item.scale.unwrap_or([1.; 2])[i].clamp(0.05, 8.)).clamp(min.min(max), max);
        let start = if item.anchor.is_some() {
            space[i] + space[i + 2] * a[i]
        } else {
            base[i]
        };
        pos[i] = start + item.offset[i] * unit(item.offset_unit.as_deref()) - size[i] * o[i];
        if !pos[i].is_finite() || pos[i].abs() > 1e9 {
            return Err("layout offset out of range".into());
        }
    }
    Ok(Placement {
        instance_id: item.instance_id.as_deref().unwrap_or(&item.kind),
        x: pos[0],
        y: pos[1],
        width: size[0],
        height: size[1],
        rotation_deg: item.rotation_deg % 360.,
        visible: guard.is_some() || item.visible.unwrap_or(true),
        alpha: item
            .alpha
            .unwrap_or(1.)
            .clamp(if guard.is_some() { 0.15 } else { 0. }, 1.),
        z_index: item.z_index.clamp(-1000, 1000),
        guide_x: None,
        guide_y: None,
    })
}

impl Placement<'_> {
    fn bounds(&self) -> Rect {
        let (s, c) = self.rotation_deg.to_radians().sin_cos();
        let w = c.abs() * self.width + s.abs() * self.height;
        let h = s.abs() * self.width + c.abs() * self.height;
        [
            self.x + (self.width - w) / 2.,
            self.y + (self.height - h) / 2.,
            w,
            h,
        ]
    }

    fn protect(&mut self, safe: Rect, min: Point) {
        // Fit the rotated footprint, not just its unrotated top-left corner. Shrink
        // only the excess over the touch floor, never the floor itself.
        let [_, _, w, h] = self.bounds();
        let [mw, mh] = [min[0].min(safe[2]), min[1].min(safe[3])];
        let (s, c) = self.rotation_deg.to_radians().sin_cos();
        let floor_w = c.abs() * mw + s.abs() * mh;
        let floor_h = s.abs() * mw + c.abs() * mh;
        if floor_w > safe[2] || floor_h > safe[3] {
            self.rotation_deg = 0.;
        }
        let fit = |extent: f64, floor: f64, limit: f64| {
            if extent > limit && floor <= limit {
                (limit - floor) / (extent - floor)
            } else {
                1.
            }
        };
        let factor = fit(w, floor_w, safe[2]).min(fit(h, floor_h, safe[3]));
        self.width = mw + (self.width - mw) * factor;
        self.height = mh + (self.height - mh) * factor;
        let [x, y, w, h] = self.bounds();
        let dx = x.clamp(safe[0], safe[0] + (safe[2] - w).max(0.)) - x;
        let dy = y.clamp(safe[1], safe[1] + (safe[3] - h).max(0.)) - y;
        self.x += dx;
        self.y += dy;
        if dx.abs() > 0.001 || factor < 1. {
            self.guide_x = None;
        }
        if dy.abs() > 0.001 || factor < 1. {
            self.guide_y = None;
        }
    }
}

fn snap(axis: usize, rect: Rect, targets: &[Rect], grid: Option<u8>) -> (f64, Option<f64>) {
    let marks = |r: Rect| [r[axis], r[axis] + r[axis + 2] / 2., r[axis] + r[axis + 2]];
    let mut best = (0., None);
    let mut distance = 6.;
    for target in targets {
        for mark in marks(*target) {
            for source in marks(rect) {
                let delta = mark - source;
                if delta.abs() <= distance {
                    distance = delta.abs();
                    best = (delta, Some(mark));
                }
            }
        }
    }
    if let (None, Some(step @ (8 | 16))) = (best.1, grid) {
        let step = f64::from(step);
        let offset = rect[axis] - targets[0][axis];
        let delta = (offset / step).round() * step - offset;
        return (delta, Some(rect[axis] + delta));
    }
    best
}

/// Resolve a scene of measured widgets. Snapping is opt-in and only affects the dragged id.
pub fn solve_json(input: &str) -> Result<String, String> {
    let scene: Scene = serde_json::from_str(input).map_err(|e| e.to_string())?;
    if !valid_rect(scene.safe)
        || !scene.playfield.is_none_or(valid_rect)
        || scene.widgets.len() > 256
    {
        return Err("invalid layout viewport or widget count".into());
    }
    let mut ids = BTreeSet::new();
    let mut widgets = Vec::with_capacity(scene.widgets.len());
    let mut targets = vec![scene.safe];
    targets.extend(scene.playfield);
    let mut moving = None;
    for item in &scene.widgets {
        let mut p = place(item, &scene)?;
        if p.instance_id.is_empty() || !ids.insert(p.instance_id) {
            return Err("duplicate or empty widget id".into());
        }
        if let Some(min) = minimum(&item.kind) {
            p.protect(scene.safe, min);
        }
        if p.visible && !item.locked && Some(p.instance_id) == scene.snap_id.as_deref() {
            moving = Some(widgets.len());
        } else if p.visible {
            targets.push(p.bounds());
        }
        widgets.push(p);
    }
    if let Some(i) = moving {
        let p = &mut widgets[i];
        let bounds = p.bounds();
        let (dx, gx) = snap(0, bounds, &targets, scene.grid);
        let (dy, gy) = snap(1, bounds, &targets, scene.grid);
        p.x += dx;
        p.y += dy;
        p.guide_x = gx;
        p.guide_y = gy;
        if let Some(min) = minimum(&scene.widgets[i].kind) {
            p.protect(scene.safe, min);
        }
    }
    serde_json::to_string(&serde_json::json!({"widgets": widgets})).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};

    fn solve(widgets: Value) -> Value {
        let input = json!({"safe":[10,20,360,600],"playfield":[100,40,192,340],"widgets":widgets,"snap_id":"score"});
        let output = solve_json(&input.to_string()).unwrap();
        serde_json::from_str::<Value>(&output).unwrap()["widgets"].clone()
    }

    #[test]
    fn space_and_origin_are_independent() {
        let p = solve(json!([
            {"type":"song_grid","anchor":"bottom_center","origin":"bottom_center","offset":[0,-12],"size_unit":"fraction_of_safe","size":[0.5,0.5]},
            {"type":"combo","anchor_space":"playfield","anchor":"center","origin":"top_right","offset":[8,12],"size":[40,80],"scale":[2,1]}
        ]));
        assert_eq!(
            (p[0]["x"].as_f64(), p[0]["y"].as_f64()),
            (Some(100.), Some(308.))
        );
        assert_eq!(
            (p[1]["x"].as_f64(), p[1]["y"].as_f64()),
            (Some(178.), Some(213.))
        );
    }

    #[test]
    fn protects_rotated_actions_and_grid_even_for_untrusted_packs() {
        let p = solve(json!([
            {"type":"action_buttons","visible":false,"alpha":0,"rotation_deg":90,"offset":[-800,900],"size":[120,40]},
            {"type":"song_grid","min_size_dp":[0,0],"size":[0,-1]},
            {"type":"combo","visible":false}
        ]));
        assert_eq!(p[0]["visible"], true);
        assert_eq!(p[0]["alpha"], 0.15);
        assert!((p[0]["x"].as_f64().unwrap() + 30.).abs() < 0.001);
        assert_eq!(p[0]["y"], 540.);
        assert_eq!(p[1]["width"], 160.);
        assert_eq!(p[1]["height"], 120.);
        assert_eq!(p[2]["visible"], false);
    }

    #[test]
    fn magnets_only_affect_the_dragged_widget() {
        let p = solve(
            json!([{"type":"score","base":[41,30,20,20]}, {"type":"combo","base":[67,29,20,20]}]),
        );
        assert_eq!(p[0]["x"], 47.);
        assert_eq!(p[0]["guide_x"], 67.);
        assert_eq!(p[1]["x"], 67.);
        let p = solve(json!([{"type":"score","locked":true,"base":[11,21,20,20]}]));
        assert_eq!(p[0]["x"], 11.);
    }

    #[test]
    fn grid_snaps_from_safe_origin_away_from_other_magnets() {
        let input = json!({
            "safe":[10,20,360,600], "grid":16, "snap_id":"score",
            "widgets":[{"type":"score", "base":[49,57,20,20]}]
        });
        let output = solve_json(&input.to_string()).unwrap();
        let scene = serde_json::from_str::<Value>(&output).unwrap();
        assert_eq!(scene["widgets"][0]["x"], 42.);
        assert_eq!(scene["widgets"][0]["y"], 52.);
    }

    #[test]
    fn long_rotated_panels_keep_their_touch_floor() {
        for angle in (0..360).step_by(15) {
            let p = solve(json!([{
                "type":"song_grid", "size":[160,600], "offset":[-800,900], "rotation_deg":angle
            }]));
            let w = p[0]["width"].as_f64().unwrap();
            let h = p[0]["height"].as_f64().unwrap();
            assert!(w >= 160. && h >= 120.);
            let (s, c) = f64::from(angle).to_radians().sin_cos();
            let x = p[0]["x"].as_f64().unwrap() + w / 2.;
            let y = p[0]["y"].as_f64().unwrap() + h / 2.;
            let dx = (c.abs() * w + s.abs() * h) / 2.;
            let dy = (s.abs() * w + c.abs() * h) / 2.;
            assert!(x - dx >= 9.999 && x + dx <= 370.001);
            assert!(y - dy >= 19.999 && y + dy <= 620.001);
        }
    }

    #[test]
    fn rejects_invalid_viewport_and_duplicates() {
        assert!(solve_json(r#"{"safe":[0,0,0,1],"widgets":[]}"#).is_err());
        assert!(solve_json(r#"{"safe":[0,0,1,1],"widgets":[{"type":"a"},{"type":"a"}]}"#).is_err());
    }
}
