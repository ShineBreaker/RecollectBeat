//! Logical playfield size and the letterbox transform.
//!
//! The rule geometry is fixed at 768x1360 (the same rectangle the arcade game uses). Only the
//! presentation scales it; the game's own layout rule is "fit by width, leave the rest to the
//! skin", but the viewer letterboxes the whole rectangle so the judged y coordinates stay
//! comparable with the captured data on any window shape.

/// Logical playfield width, sourced from the simulation geometry.
pub const PLAY_W: f32 = rbsim::SCREEN_W as f32;
/// Logical playfield height, sourced from the simulation geometry.
pub const PLAY_H: f32 = rbsim::SCREEN_H as f32;
/// Top border line shared by the simulation and the renderer.
pub const BORDER_TOP: f32 = rbsim::geometry::BORDER_TOP as f32;
/// Bottom border line shared by the simulation and the renderer.
pub const BORDER_BOTTOM: f32 = rbsim::geometry::BORDER_BOTTOM as f32;
/// Local judgement line shared by the simulation and the renderer.
pub const LINE_1P: f32 = rbsim::geometry::LINE_1P as f32;
/// Horizontal border inset shared by the simulation and the renderer.
pub const BORDER_X: f32 = rbsim::geometry::BORDER_INSET as f32;
/// Top edge of the local hit tint, derived from the simulation's measured hit threshold.
pub const HIT_ZONE_INSET: f32 = (rbsim::geometry::LINE_1P - rbsim::judge::MIN_BOTTOM_HIT_Y) as f32;

/// How the logical field maps onto a surface whose aspect differs from 768x1360.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Fit {
    /// Uniform scale, centred, bars on the unused axis. The whole judgement geometry stays
    /// visible; used by the web viewer, where embedding inside a page makes arbitrary canvas
    /// shapes normal.
    #[default]
    Letterbox,
    /// Width fills the surface exactly. Vertically the field centres when it fits — the slack
    /// splits evenly above and below — and aligns to the bottom when it overflows, so the dead
    /// top margin crops first and both judgement lines plus the lower entry edge — everything
    /// touchable — always stays visible. This matches the phone use case: the original cabinet
    /// fits by width too. Portrait phones are usually taller than the 768x1360 aspect and get
    /// the centred presentation; wider screens (tablets, unfolded foldables) keep the
    /// bottom-aligned crop. Touch input uses the same inverse mapping, so cropped rows are
    /// unreachable — correct, since they carry no judgable geometry.
    WidthFirst,
}

fn fit_scale_offsets(width: u32, height: u32, fit: Fit) -> (f32, f32, f32) {
    let w = width.max(1) as f32;
    let h = height.max(1) as f32;
    let scale = match fit {
        Fit::Letterbox => (w / PLAY_W).min(h / PLAY_H),
        // Width is the sizing dimension on a phone regardless of height: wider screens crop
        // margin vertically, narrower (taller) ones gain margin. Exactly the cabinet rule.
        Fit::WidthFirst => w / PLAY_W,
    };
    let panel_w = PLAY_W * scale;
    let panel_h = PLAY_H * scale;
    let oy = match fit {
        Fit::Letterbox => (h - panel_h) * 0.5,
        // Centre the slack on tall screens (positive); keep the bottom flush when the field
        // overflows (negative) so the lower judgement line never leaves the surface.
        Fit::WidthFirst => {
            if panel_h <= h {
                (h - panel_h) * 0.5
            } else {
                h - panel_h
            }
        }
    };
    (scale, (w - panel_w) * 0.5, oy)
}

/// The playfield rectangle in physical pixels, clipped to the canvas: `(x, y, width, height)`.
///
/// The renderer uses this as a scissor rectangle so objects on exit routes cannot draw over the
/// margins outside the field.
pub fn playfield_rect_fit(width: u32, height: u32, fit: Fit) -> (u32, u32, u32, u32) {
    let w = width.max(1) as f32;
    let h = height.max(1) as f32;
    let (scale, ox, oy) = fit_scale_offsets(width, height, fit);
    let panel_w = PLAY_W * scale;
    let panel_h = PLAY_H * scale;
    let x0 = ox.floor().clamp(0.0, w) as u32;
    let y0 = oy.floor().clamp(0.0, h) as u32;
    let x1 = (ox + panel_w).ceil().clamp(0.0, w) as u32;
    let y1 = (oy + panel_h).ceil().clamp(0.0, h) as u32;
    (x0, y0, (x1 - x0).max(1), (y1 - y0).max(1))
}

/// Visible rows between the cabinet borders, excluding the HUD above and below.
pub fn field_effect_rect_fit(width: u32, height: u32, fit: Fit) -> (u32, u32, u32, u32) {
    field_effect_rect_between_fit(width, height, fit, BORDER_TOP, BORDER_BOTTOM)
}

/// [`field_effect_rect_fit`] with caller-supplied border rows. HI-SPEED moves the semantic
/// borders used by local MISS sparks and wall hits, while the full-screen stage frame and the
/// independent stage-damage movie remain fixed.
pub fn field_effect_rect_between_fit(
    width: u32,
    height: u32,
    fit: Fit,
    top: f32,
    bottom: f32,
) -> (u32, u32, u32, u32) {
    let (x, _, w, _) = playfield_rect_fit(width, height, fit);
    let (scale, _, oy) = fit_scale_offsets(width, height, fit);
    let row = |y: f32| (oy + y * scale).round().clamp(0.0, height as f32) as u32;
    let top = row(top);
    (x, top, w, row(bottom).saturating_sub(top))
}

/// [`playfield_rect_fit`] with the default letterbox fit.
pub fn playfield_rect(width: u32, height: u32) -> (u32, u32, u32, u32) {
    playfield_rect_fit(width, height, Fit::Letterbox)
}

/// Playfield -> NDC transform for a canvas of `width` x `height` physical pixels.
///
/// Returns `(scale, offset)` such that `ndc = logical * scale + offset`. The playfield is scaled
/// uniformly and centred, producing bars on the unused axis under the letterbox fit.
pub fn view_transform_fit(width: u32, height: u32, fit: Fit) -> ([f32; 2], [f32; 2]) {
    let w = width.max(1) as f32;
    let h = height.max(1) as f32;
    let (scale, ox, oy) = fit_scale_offsets(width, height, fit);
    (
        [2.0 * scale / w, -2.0 * scale / h],
        [2.0 * ox / w - 1.0, 1.0 - 2.0 * oy / h],
    )
}

/// [`view_transform_fit`] with the default letterbox fit.
pub fn view_transform(width: u32, height: u32) -> ([f32; 2], [f32; 2]) {
    view_transform_fit(width, height, Fit::Letterbox)
}

/// Inverse of the view transform: a surface pixel to logical playfield pixels, or `None` when
/// the pixel lies outside the 768x1360 field (a letterbox bar, or a row cropped away under the
/// width-first fit). Touch coordinates are converted with this before they reach the simulation.
pub fn playfield_to_logical_fit(
    px: f32,
    py: f32,
    width: u32,
    height: u32,
    fit: Fit,
) -> Option<(i32, i32)> {
    let (scale, ox, oy) = fit_scale_offsets(width, height, fit);
    let lx = (px - ox) / scale;
    let ly = (py - oy) / scale;
    if (0.0..PLAY_W).contains(&lx) && (0.0..PLAY_H).contains(&ly) {
        Some((lx.round() as i32, ly.round() as i32))
    } else {
        None
    }
}

/// [`playfield_to_logical_fit`] but clamps to the logical playfield edge instead of returning
/// `None` for out-of-bounds pixels. Used for active touches (`Move`/`Up`) so a finger that drifts
/// slightly outside the field during a drag keeps its last in-field position instead of freezing.
pub fn playfield_to_logical_clamped_fit(
    px: f32,
    py: f32,
    width: u32,
    height: u32,
    fit: Fit,
) -> (i32, i32) {
    let (scale, ox, oy) = fit_scale_offsets(width, height, fit);
    let lx = ((px - ox) / scale).clamp(0.0, PLAY_W - 1.0);
    let ly = ((py - oy) / scale).clamp(0.0, PLAY_H - 1.0);
    (lx.round() as i32, ly.round() as i32)
}

/// [`playfield_to_logical_fit`] with the default letterbox fit.
pub fn playfield_to_logical(px: f32, py: f32, width: u32, height: u32) -> Option<(i32, i32)> {
    playfield_to_logical_fit(px, py, width, height, Fit::Letterbox)
}

/// Default tilt angle in degrees for the tilted track.
pub const DEFAULT_TILT_DEG: f32 = 45.0;
/// Minimum tilt angle in degrees.
pub const MIN_TILT_DEG: f32 = 0.0;
/// Maximum tilt angle in degrees.
pub const MAX_TILT_DEG: f32 = 60.0;
/// Minimum top-down lane cover ratio (0%).
pub const MIN_LANE_COVER: f32 = 0.0;
/// Maximum top-down lane cover ratio (70%).
pub const MAX_LANE_COVER: f32 = 0.70;
/// Default overall scene scale.
pub const DEFAULT_SCENE_SCALE: f32 = 1.0;
/// Minimum scene scale.
pub const MIN_SCENE_SCALE: f32 = 0.50;
/// Maximum scene scale.
pub const MAX_SCENE_SCALE: f32 = 1.25;

/// Camera distance used by the tilted-track perspective projection.
const CAMERA_D: f32 = 1.20;
/// Half logical playfield width, the horizontal normalisation factor.
const HALF_W: f32 = PLAY_W * 0.5;
/// Tilt angle from which the small-tilt guard is fully released.
const GUARD_RELEASE_DEG: f32 = 35.0;

/// Tilted-track presentation settings. The defaults keep the legacy flat 2D view.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlayfieldPerspective {
    pub enabled: bool,
    /// Tilt angle in degrees (clamped to 0.0..=60.0, default 45.0).
    pub tilt_deg: f32,
    /// Top-down lane cover ratio of the runway BORDER_TOP..LINE_1P (clamped to 0.0..=0.70,
    /// default 0.0).
    pub lane_cover: f32,
    /// Overall playfield/track scale (clamped to 0.50..=1.25, default 1.0).
    pub scene_scale: f32,
}

impl Default for PlayfieldPerspective {
    fn default() -> Self {
        Self {
            enabled: false,
            tilt_deg: DEFAULT_TILT_DEG,
            lane_cover: MIN_LANE_COVER,
            scene_scale: DEFAULT_SCENE_SCALE,
        }
    }
}

impl PlayfieldPerspective {
    /// Clamp the settings into their legal ranges and replace non-finite values with defaults.
    pub fn sanitized(self) -> Self {
        let tilt_deg = if self.tilt_deg.is_finite() {
            self.tilt_deg.clamp(MIN_TILT_DEG, MAX_TILT_DEG)
        } else {
            DEFAULT_TILT_DEG
        };
        let lane_cover = if self.lane_cover.is_finite() {
            self.lane_cover.clamp(MIN_LANE_COVER, MAX_LANE_COVER)
        } else {
            MIN_LANE_COVER
        };
        let scene_scale = if self.scene_scale.is_finite() {
            self.scene_scale.clamp(MIN_SCENE_SCALE, MAX_SCENE_SCALE)
        } else {
            DEFAULT_SCENE_SCALE
        };
        Self {
            enabled: self.enabled,
            tilt_deg,
            lane_cover,
            scene_scale,
        }
    }

    /// Whether the projection should use the tilted 3D pose on a surface of this size.
    pub fn is_tilted(self, width: u32, height: u32) -> bool {
        let sanitized = self.sanitized();
        sanitized.enabled && width > height && sanitized.tilt_deg > 0.5
    }

    /// Logical y of the lane cover's lower edge, or `None` when the cover is effectively closed
    /// (ratio <= 0.001).
    pub fn cover_bottom_y(self) -> Option<f32> {
        let sanitized = self.sanitized();
        if sanitized.lane_cover > 0.001 {
            Some(BORDER_TOP + sanitized.lane_cover * (LINE_1P - BORDER_TOP))
        } else {
            None
        }
    }
}

/// Resolved view geometry for one surface size.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlayfieldView {
    pub width: u32,
    pub height: u32,
    pub fit: Fit,
    pub perspective: PlayfieldPerspective,
}

impl PlayfieldView {
    /// Resolve this view into a concrete projection.
    pub fn projection(&self) -> PlayfieldProjection {
        PlayfieldProjection::from_view(self)
    }
}

/// Resolved logical -> clip projection together with its exact inverse.
///
/// `homography` maps `(lx, ly, 1)` to clip coordinates `(cx, cy, cw)`; `ndc = (cx/cw, cy/cw)`.
/// `inv_homography` maps NDC homogeneous `(nx, ny, 1)` back to `[lx*k, ly*k, k]`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlayfieldProjection {
    /// Logical -> clip `(cx, cy, cw)` row-major 3x3 matrix.
    ///
    /// In the flat 2D pose this reduces exactly to
    /// `[[scale_x, 0, off_x], [0, scale_y, off_y], [0, 0, 1]]`.
    pub homography: [[f32; 3]; 3],
    /// Exact analytical inverse of [`Self::homography`].
    pub inv_homography: [[f32; 3]; 3],
    /// `true` when the tilted 3D pose is active.
    pub is_perspective: bool,
    /// Effective tilt angle in degrees (`0.0` in the flat 2D pose).
    pub tilt_deg: f32,
    /// Vertical squash applied to upright billboards. `1.0` in the flat pose; in the tilted pose
    /// `1.0 - 0.20 * (1.0 - cos(theta))` (~0.94 at 45 degrees).
    pub upright_squash_y: f32,
    /// Logical y that projects onto the top screen edge (`sy = 0`) in the tilted pose, clamped
    /// to `-3000.0..=BORDER_TOP`. In the flat pose this is `BORDER_TOP` (no extension).
    pub far_horizon_logical_y: f32,
    width: u32,
    height: u32,
    ortho_scale: f32,
    ortho_ox: f32,
    ortho_oy: f32,
    perspective_a: f32,
    perspective_hw: f32,
}

impl PlayfieldProjection {
    /// Resolve a [`PlayfieldView`] into its projection.
    pub fn from_view(view: &PlayfieldView) -> Self {
        let width = view.width;
        let height = view.height;
        let w = width.max(1) as f32;
        let h = height.max(1) as f32;
        let perspective = view.perspective.sanitized();

        if perspective.is_tilted(width, height) {
            let theta = perspective.tilt_deg.to_radians();
            let sin = theta.sin();
            let cos = theta.cos();
            let base_hw = (0.70 * h).min(0.44 * w);
            let guard = fit_guard(perspective.tilt_deg, base_hw, h);
            let hw = base_hw * guard * perspective.scene_scale;
            let y_judge = 0.79 * h;
            let a = sin / CAMERA_D;
            let cy_norm = LINE_1P / HALF_W;
            let w0 = 1.0 + a * cy_norm;
            let w1 = -a / HALF_W;
            let ax = 2.0 * hw / w;
            let ky = 1.0 - 2.0 * y_judge / h;
            let by = 2.0 * hw * cos / h;
            let homography = [
                [ax / HALF_W, 0.0, -ax],
                [0.0, ky * w1 - by / HALF_W, ky * w0 + by * cy_norm],
                [0.0, w1, w0],
            ];
            let inv_homography = invert_homography(&homography);
            let horizon_denominator = hw * cos - y_judge * a;
            let far_horizon_logical_y = if horizon_denominator > 1e-6 {
                let v_top = y_judge / horizon_denominator;
                (LINE_1P - HALF_W * v_top).clamp(-3000.0, BORDER_TOP)
            } else {
                // The horizon sits at or inside the top edge; extend the track grid as far as
                // the clamp allows so the renderer still reaches the horizon fade.
                -3000.0
            };
            Self {
                homography,
                inv_homography,
                is_perspective: true,
                tilt_deg: perspective.tilt_deg,
                upright_squash_y: 1.0 - 0.20 * (1.0 - cos),
                far_horizon_logical_y,
                width,
                height,
                ortho_scale: 0.0,
                ortho_ox: 0.0,
                ortho_oy: 0.0,
                perspective_a: a,
                perspective_hw: hw,
            }
        } else {
            // 2D pose. In portrait the caller's fit is honoured unchanged and `scene_scale` is
            // deliberately ignored to keep the existing phone WidthFirst presentation intact.
            // In landscape the field always uses Letterbox (WidthFirst would crop the upper
            // judgement line away) and `scene_scale` zooms the centred panel around the screen
            // centre.
            let effective_fit = if width > height && view.fit == Fit::WidthFirst {
                Fit::Letterbox
            } else {
                view.fit
            };
            let (mut scale, mut ox, mut oy) = fit_scale_offsets(width, height, effective_fit);
            if width > height {
                scale *= perspective.scene_scale;
                ox = (w - PLAY_W * scale) * 0.5;
                oy = (h - PLAY_H * scale) * 0.5;
            }
            let scale_x = 2.0 * scale / w;
            let scale_y = -2.0 * scale / h;
            let off_x = 2.0 * ox / w - 1.0;
            let off_y = 1.0 - 2.0 * oy / h;
            let homography = [
                [scale_x, 0.0, off_x],
                [0.0, scale_y, off_y],
                [0.0, 0.0, 1.0],
            ];
            Self {
                homography,
                inv_homography: invert_homography(&homography),
                is_perspective: false,
                tilt_deg: 0.0,
                upright_squash_y: 1.0,
                far_horizon_logical_y: BORDER_TOP,
                width,
                height,
                ortho_scale: scale,
                ortho_ox: ox,
                ortho_oy: oy,
                perspective_a: 0.0,
                perspective_hw: 0.0,
            }
        }
    }

    fn width_f(&self) -> f32 {
        self.width.max(1) as f32
    }

    fn height_f(&self) -> f32 {
        self.height.max(1) as f32
    }

    /// Project a logical playfield point to NDC, or `None` when the homogeneous clip w is not
    /// positive (`cw <= 1e-4`).
    pub fn logical_to_ndc(&self, lx: f32, ly: f32) -> Option<[f32; 2]> {
        let m = &self.homography;
        let cx = m[0][0] * lx + m[0][1] * ly + m[0][2];
        let cy = m[1][0] * lx + m[1][1] * ly + m[1][2];
        let cw = m[2][0] * lx + m[2][1] * ly + m[2][2];
        if cw <= 1e-4 {
            return None;
        }
        Some([cx / cw, cy / cw])
    }

    /// Project a logical playfield point to physical surface pixels.
    pub fn logical_to_pixel(&self, lx: f32, ly: f32) -> Option<[f32; 2]> {
        // Evaluate in f64 and round only the final pixels so perspective foreshortening near
        // the far edge does not amplify intermediate f32 NDC rounding above 1e-3 logical px.
        let m = &self.homography;
        let lx = f64::from(lx);
        let ly = f64::from(ly);
        let cx = f64::from(m[0][0]) * lx + f64::from(m[0][1]) * ly + f64::from(m[0][2]);
        let cy = f64::from(m[1][0]) * lx + f64::from(m[1][1]) * ly + f64::from(m[1][2]);
        let cw = f64::from(m[2][0]) * lx + f64::from(m[2][1]) * ly + f64::from(m[2][2]);
        if cw <= 1e-4 {
            return None;
        }
        let w = f64::from(self.width_f());
        let h = f64::from(self.height_f());
        Some([
            ((cx / cw + 1.0) * 0.5 * w) as f32,
            ((1.0 - cy / cw) * 0.5 * h) as f32,
        ])
    }

    /// Continuous inverse of [`Self::logical_to_pixel`] without logical bounds or rounding.
    fn pixel_to_logical_f32(&self, px: f32, py: f32) -> Option<(f32, f32)> {
        if !self.is_perspective {
            // Keep the legacy planar inverse arithmetic bit-identical.
            let lx = (px - self.ortho_ox) / self.ortho_scale;
            let ly = (py - self.ortho_oy) / self.ortho_scale;
            return Some((lx, ly));
        }
        let w = f64::from(self.width_f());
        let h = f64::from(self.height_f());
        let nx = 2.0 * f64::from(px) / w - 1.0;
        let ny = 1.0 - 2.0 * f64::from(py) / h;
        let m = invert_homography_f64(&self.homography);
        let hx = m[0][0] * nx + m[0][1] * ny + m[0][2];
        let hy = m[1][0] * nx + m[1][1] * ny + m[1][2];
        let k = m[2][0] * nx + m[2][1] * ny + m[2][2];
        if k <= 1e-4 {
            return None;
        }
        Some(((hx / k) as f32, (hy / k) as f32))
    }

    /// Map a surface pixel to logical playfield pixels, or `None` when the point is out of the
    /// half-open logical field `[0, PLAY_W) x [0, PLAY_H)` or behind the camera/horizon.
    pub fn pixel_to_logical(&self, px: f32, py: f32) -> Option<(i32, i32)> {
        let (mut lx, mut ly) = self.pixel_to_logical_f32(px, py)?;
        if self.is_perspective {
            // Snap float noise at the inclusive lower edge; the upper edge stays half-open.
            if lx < 0.0 && lx > -1e-3 {
                lx = 0.0;
            }
            if ly < 0.0 && ly > -1e-3 {
                ly = 0.0;
            }
        }
        if (0.0..PLAY_W).contains(&lx) && (0.0..PLAY_H).contains(&ly) {
            Some((lx.round() as i32, ly.round() as i32))
        } else {
            None
        }
    }

    /// [`Self::pixel_to_logical`] clamped to `[0, 767] x [0, 1359]` for active touches.
    ///
    /// When a tilted point lies above the vanishing line (`k <= 1e-4`), the result falls back
    /// to `y = 0` and the screen-half edge (`x = 0` on the left half, `767` on the right half).
    pub fn pixel_to_logical_clamped(&self, px: f32, py: f32) -> (i32, i32) {
        if !self.is_perspective {
            let lx = ((px - self.ortho_ox) / self.ortho_scale).clamp(0.0, PLAY_W - 1.0);
            let ly = ((py - self.ortho_oy) / self.ortho_scale).clamp(0.0, PLAY_H - 1.0);
            return (lx.round() as i32, ly.round() as i32);
        }
        match self.pixel_to_logical_f32(px, py) {
            Some((lx, ly)) => {
                let lx = lx.clamp(0.0, PLAY_W - 1.0);
                let ly = ly.clamp(0.0, PLAY_H - 1.0);
                (lx.round() as i32, ly.round() as i32)
            }
            None => {
                let x = if px < self.width_f() * 0.5 {
                    0
                } else {
                    PLAY_W as i32 - 1
                };
                (x, 0)
            }
        }
    }

    /// Physical pixels per logical pixel at logical row `ly` (horizontal track-width scale in
    /// the tilted pose; the uniform scale in the flat pose).
    pub fn logical_scale_at(&self, ly: f32) -> f32 {
        if !self.is_perspective {
            return self.ortho_scale;
        }
        let v = (LINE_1P - ly) / HALF_W;
        let w = 1.0 + self.perspective_a * v;
        if w <= 1e-4 {
            0.0
        } else {
            self.perspective_hw / (HALF_W * w)
        }
    }

    /// Scissor rectangle in physical pixels: the whole surface in the tilted pose, the resolved
    /// playfield rectangle in the flat pose.
    pub fn scissor_rect(&self) -> (u32, u32, u32, u32) {
        if self.is_perspective {
            return (0, 0, self.width, self.height);
        }
        let w = self.width_f();
        let h = self.height_f();
        let panel_w = PLAY_W * self.ortho_scale;
        let panel_h = PLAY_H * self.ortho_scale;
        let x0 = self.ortho_ox.floor().clamp(0.0, w) as u32;
        let y0 = self.ortho_oy.floor().clamp(0.0, h) as u32;
        let x1 = (self.ortho_ox + panel_w).ceil().clamp(0.0, w) as u32;
        let y1 = (self.ortho_oy + panel_h).ceil().clamp(0.0, h) as u32;
        (x0, y0, (x1 - x0).max(1), (y1 - y0).max(1))
    }
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Small-tilt protection for the projected half-width.
///
/// At and above 35 degrees this is exactly 1.0, preserving the reference 45 degree geometry.
/// Below 35 degrees it releases the 0 degree fit (which pins BORDER_TOP at 0.04 H) to 1.0 with
/// smoothstep, capped by the exact per-angle limit so BORDER_TOP never climbs above 0.04 H at
/// intermediate angles. The result is continuous and non-decreasing in tilt.
/// Evaluated at the reference `scene_scale = 1.0`; callers scale `hw` by `scene_scale` afterwards.
fn fit_guard(tilt_deg: f32, base_hw: f32, height: f32) -> f32 {
    if tilt_deg >= GUARD_RELEASE_DEG {
        return 1.0;
    }
    let theta = tilt_deg.to_radians();
    let v_top = (LINE_1P - BORDER_TOP) / HALF_W;
    let w_top = 1.0 + theta.sin() * v_top / CAMERA_D;
    let cos = theta.cos();
    let exact = (0.75 * height * w_top) / (v_top * cos * base_hw);
    let at_zero = (0.75 * height / (v_top * base_hw)).min(1.0);
    let t = smoothstep(0.0, GUARD_RELEASE_DEG, tilt_deg);
    let eased = at_zero + (1.0 - at_zero) * t;
    eased.min(exact.min(1.0))
}

/// Analytical inverse of a 3x3 row-major homography in `f64`.
fn invert_homography_f64(m: &[[f32; 3]; 3]) -> [[f64; 3]; 3] {
    let h00 = f64::from(m[0][0]);
    let h01 = f64::from(m[0][1]);
    let h02 = f64::from(m[0][2]);
    let h10 = f64::from(m[1][0]);
    let h11 = f64::from(m[1][1]);
    let h12 = f64::from(m[1][2]);
    let h20 = f64::from(m[2][0]);
    let h21 = f64::from(m[2][1]);
    let h22 = f64::from(m[2][2]);

    let c00 = h11 * h22 - h12 * h21;
    let c01 = h12 * h20 - h10 * h22;
    let c02 = h10 * h21 - h11 * h20;
    let c10 = h02 * h21 - h01 * h22;
    let c11 = h00 * h22 - h02 * h20;
    let c12 = h01 * h20 - h00 * h21;
    let c20 = h01 * h12 - h02 * h11;
    let c21 = h02 * h10 - h00 * h12;
    let c22 = h00 * h11 - h01 * h10;
    let det = h00 * c00 + h01 * c01 + h02 * c02;
    let inv = 1.0 / det;
    [
        [c00 * inv, c10 * inv, c20 * inv],
        [c01 * inv, c11 * inv, c21 * inv],
        [c02 * inv, c12 * inv, c22 * inv],
    ]
}

/// Analytical inverse of a 3x3 row-major homography.
fn invert_homography(m: &[[f32; 3]; 3]) -> [[f32; 3]; 3] {
    let inv = invert_homography_f64(m);
    [
        [inv[0][0] as f32, inv[0][1] as f32, inv[0][2] as f32],
        [inv[1][0] as f32, inv[1][1] as f32, inv[1][2] as f32],
        [inv[2][0] as f32, inv[2][1] as f32, inv[2][2] as f32],
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pixel_to_logical_inverts_the_letterbox() {
        assert_eq!(
            playfield_to_logical(384.0, 680.0, 768, 1360),
            Some((384, 680))
        );
        // Side bars on a wide canvas.
        assert_eq!(playfield_to_logical(416.0, 0.0, 1600, 1360), Some((0, 0)));
        assert_eq!(playfield_to_logical(415.0, 10.0, 1600, 1360), None);
        assert_eq!(playfield_to_logical(1200.0, 10.0, 1600, 1360), None);
        // Scaled down: a 384x680 surface is half size.
        assert_eq!(
            playfield_to_logical(192.0, 340.0, 384, 680),
            Some((384, 680))
        );
        assert_eq!(
            playfield_to_logical(10.0, 679.0, 384, 680),
            Some((20, 1358))
        );
    }

    #[test]
    fn corners_map_to_ndc_corners() {
        let (scale, offset) = view_transform(768, 1360);
        let map = |x: f32, y: f32| [x * scale[0] + offset[0], y * scale[1] + offset[1]];
        let top_left = map(0.0, 0.0);
        let bottom_right = map(PLAY_W, PLAY_H);
        assert!((top_left[0] + 1.0).abs() < 1e-6);
        assert!((top_left[1] - 1.0).abs() < 1e-6);
        assert!((bottom_right[0] - 1.0).abs() < 1e-6);
        assert!((bottom_right[1] + 1.0).abs() < 1e-6);
    }

    #[test]
    fn scissor_rect_matches_the_letterbox() {
        assert_eq!(playfield_rect(768, 1360), (0, 0, 768, 1360));
        assert_eq!(playfield_rect(1600, 1360), (416, 0, 768, 1360));
        let (x, y, w, h) = playfield_rect(1400, 1000);
        assert!(x > 0 && x + w <= 1400);
        assert_eq!((y, h), (0, 1000));
    }

    #[test]
    fn hi_speed_effect_rect_follows_the_semantic_borders() {
        assert_eq!(
            field_effect_rect_between_fit(768, 1360, Fit::Letterbox, 80.0, 1222.0),
            field_effect_rect_fit(768, 1360, Fit::Letterbox)
        );
        assert_eq!(
            field_effect_rect_between_fit(768, 1360, Fit::Letterbox, -814.0, 1346.0),
            (0, 0, 768, 1346)
        );
    }

    #[test]
    fn width_first_centres_the_vertical_slack_on_tall_surfaces() {
        // A 1080x2340 phone: the width-first field is 1315.2 tall, so 1024.8 of slack centres
        // as 512.4 above and below instead of opening a dead band at the top.
        let (scale, ox, oy) = fit_scale_offsets(1080, 2340, Fit::WidthFirst);
        assert_eq!(ox, 0.0);
        let slack = 2340.0 - scale * PLAY_H;
        assert!((oy - slack * 0.5).abs() < 0.001);
        // Both judgement lines land inside the surface.
        // Both arcade judgement lines (LINE_2P 204, LINE_1P 1098) land inside the surface.
        for line in [204.0, 1098.0] {
            let surface_y = line * scale + oy;
            assert!((0.0..=2340.0).contains(&surface_y));
        }
        // Round trip (exact, scale 45/32): the logical bottom edge is back where it started.
        let logical =
            playfield_to_logical_fit(540.0, 1359.0 * scale + oy, 1080, 2340, Fit::WidthFirst);
        assert_eq!(logical, Some((384, 1359)));
    }

    #[test]
    fn width_first_keeps_the_bottom_flush_when_the_field_overflows() {
        // A 1024x600 tablet in landscape: the field overflows upwards, the bottom row stays
        // flush at the surface bottom and logical rows above the crop line have no matching
        // surface pixel, so no touch can ever reach them.
        let (scale, _ox, oy) = fit_scale_offsets(1024, 600, Fit::WidthFirst);
        assert_eq!(oy, 600.0 - scale * PLAY_H);
        assert!(oy < 0.0);
        // Exact: scale 4/3, so the bottom surface row maps back onto logical row 1359.
        assert_eq!(
            playfield_to_logical_fit(512.0, 599.0, 1024, 600, Fit::WidthFirst),
            Some((384, 1359))
        );
        // The surface top edge already sits deep inside the field: every logical row above
        // it is cropped away from both sight and touch.
        let (_, top_row) =
            playfield_to_logical_fit(512.0, 0.0, 1024, 600, Fit::WidthFirst).unwrap();
        assert!(top_row > 0);
        // The invariant the crop protects: the local judgement line (LINE_1P 1098) and
        // everything below it stays visible and touchable. The opposing line sits inside the
        // dead top margin on a surface this wide, which is the accepted trade of the fit.
        let line_surface = 1098.0 * scale + oy;
        assert!((0.0..=600.0).contains(&line_surface));
    }

    #[test]
    fn wide_canvas_adds_side_bars() {
        let (scale, offset) = view_transform(1600, 1360);
        assert!((scale[0] - 2.0 / 1600.0).abs() < 1e-6);
        assert!(offset[0] > -1.0 && offset[0] < 0.0);
        assert!((offset[1] - 1.0).abs() < 1e-6);
    }

    #[test]
    fn display_geometry_uses_simulation_constants() {
        assert_eq!(PLAY_W, rbsim::SCREEN_W as f32);
        assert_eq!(PLAY_H, rbsim::SCREEN_H as f32);
        assert_eq!(BORDER_TOP, rbsim::geometry::BORDER_TOP as f32);
        assert_eq!(BORDER_BOTTOM, rbsim::geometry::BORDER_BOTTOM as f32);
        assert_eq!(BORDER_X, rbsim::geometry::BORDER_INSET as f32);
        assert_eq!(HIT_ZONE_INSET, 122.0);
    }

    #[test]
    fn clamped_fit_maps_out_of_bounds_to_playfield_edges() {
        // Tall phone (1080x2340, WidthFirst): playfield is centred vertically with side slack 0.
        let (scale, ox, oy) = fit_scale_offsets(1080, 2340, Fit::WidthFirst);
        assert_eq!(ox, 0.0);
        let panel_h = PLAY_H * scale;
        let slack = 2340.0 - panel_h;
        assert!((oy - slack * 0.5).abs() < 0.001);

        // Far left / right clamp X to logical edges.
        assert_eq!(
            playfield_to_logical_clamped_fit(-100.0, 1200.0, 1080, 2340, Fit::WidthFirst),
            (
                0,
                playfield_to_logical_clamped_fit(0.0, 1200.0, 1080, 2340, Fit::WidthFirst).1
            )
        );
        assert_eq!(
            playfield_to_logical_clamped_fit(2000.0, 1200.0, 1080, 2340, Fit::WidthFirst),
            (
                767,
                playfield_to_logical_clamped_fit(1079.0, 1200.0, 1080, 2340, Fit::WidthFirst).1
            )
        );

        // Above the top bar clamps to y=0.
        assert_eq!(
            playfield_to_logical_clamped_fit(540.0, -50.0, 1080, 2340, Fit::WidthFirst),
            (384, 0)
        );
        // Below the bottom bar clamps to the last logical row (1359).
        assert_eq!(
            playfield_to_logical_clamped_fit(540.0, 5000.0, 1080, 2340, Fit::WidthFirst),
            (384, 1359)
        );

        // A point 30px below the visible playfield bottom clamps to the bottom edge.
        let bottom_surface_y = (PLAY_H - 1.0) * scale + oy;
        let clamped = playfield_to_logical_clamped_fit(
            540.0,
            bottom_surface_y + 30.0,
            1080,
            2340,
            Fit::WidthFirst,
        );
        assert_eq!(clamped.0, 384);
        assert_eq!(clamped.1, 1359);

        // Wide tablet (1024x600, WidthFirst): bottom flush, top crops.
        let (scale2, _ox2, oy2) = fit_scale_offsets(1024, 600, Fit::WidthFirst);
        assert!(oy2 < 0.0);
        // Above the surface top (py negative) moves toward logical 0; far above clamps to 0.
        let top_visible =
            playfield_to_logical_clamped_fit(512.0, 0.0, 1024, 600, Fit::WidthFirst).1;
        let above = playfield_to_logical_clamped_fit(512.0, -10.0, 1024, 600, Fit::WidthFirst).1;
        assert!(above < top_visible);
        assert_eq!(
            playfield_to_logical_clamped_fit(512.0, -100000.0, 1024, 600, Fit::WidthFirst).1,
            0
        );
        // Below bottom clamps to last row.
        assert_eq!(
            playfield_to_logical_clamped_fit(512.0, 700.0, 1024, 600, Fit::WidthFirst),
            (384, 1359)
        );
        // Left/right off-screen clamp X.
        assert_eq!(
            playfield_to_logical_clamped_fit(-1.0, 300.0, 1024, 600, Fit::WidthFirst).0,
            0
        );
        assert_eq!(
            playfield_to_logical_clamped_fit(2000.0, 300.0, 1024, 600, Fit::WidthFirst).0,
            767
        );
        // A point inside remains identical to the unclamped mapping.
        let inside = playfield_to_logical_fit(512.0, 300.0, 1024, 600, Fit::Letterbox).unwrap();
        let inside_clamped =
            playfield_to_logical_clamped_fit(512.0, 300.0, 1024, 600, Fit::Letterbox);
        assert_eq!(inside, inside_clamped);
        let _ = scale2;
    }
    fn assert_close(actual: f32, expected: f32, tol: f32) {
        assert!(
            (actual - expected).abs() <= tol,
            "expected {expected}, got {actual} (tol {tol})"
        );
    }

    fn tilted_view(width: u32, height: u32, tilt_deg: f32, scene_scale: f32) -> PlayfieldView {
        PlayfieldView {
            width,
            height,
            fit: Fit::Letterbox,
            perspective: PlayfieldPerspective {
                enabled: true,
                tilt_deg,
                lane_cover: 0.0,
                scene_scale,
            },
        }
    }

    fn flat_view(width: u32, height: u32, fit: Fit) -> PlayfieldView {
        PlayfieldView {
            width,
            height,
            fit,
            perspective: PlayfieldPerspective::default(),
        }
    }

    #[test]
    fn perspective_defaults_sanitize_and_lane_cover_contract() {
        let defaults = PlayfieldPerspective::default();
        assert_eq!(
            defaults,
            PlayfieldPerspective {
                enabled: false,
                tilt_deg: 45.0,
                lane_cover: 0.0,
                scene_scale: 1.0,
            }
        );
        assert_eq!(DEFAULT_TILT_DEG, 45.0);
        assert_eq!(MIN_TILT_DEG, 0.0);
        assert_eq!(MAX_TILT_DEG, 60.0);
        assert_eq!(MIN_LANE_COVER, 0.0);
        assert_eq!(MAX_LANE_COVER, 0.70);
        assert_eq!(DEFAULT_SCENE_SCALE, 1.0);
        assert_eq!(MIN_SCENE_SCALE, 0.50);
        assert_eq!(MAX_SCENE_SCALE, 1.25);
        assert_eq!(defaults.cover_bottom_y(), None);

        let threshold = PlayfieldPerspective {
            lane_cover: 0.001,
            ..defaults
        };
        assert_eq!(threshold.cover_bottom_y(), None);
        let half = PlayfieldPerspective {
            lane_cover: 0.5,
            ..defaults
        };
        assert_close(
            half.cover_bottom_y().unwrap(),
            BORDER_TOP + 0.5 * (LINE_1P - BORDER_TOP),
            1e-4,
        );

        for lane_cover in [f32::INFINITY, f32::NAN] {
            assert_eq!(
                PlayfieldPerspective {
                    lane_cover,
                    ..defaults
                }
                .cover_bottom_y(),
                None
            );
        }
        let over = PlayfieldPerspective {
            lane_cover: 2.0,
            ..defaults
        };
        assert_close(
            over.cover_bottom_y().unwrap(),
            BORDER_TOP + MAX_LANE_COVER * (LINE_1P - BORDER_TOP),
            1e-4,
        );

        let bad = PlayfieldPerspective {
            enabled: true,
            tilt_deg: f32::NAN,
            lane_cover: f32::INFINITY,
            scene_scale: f32::NAN,
        };
        assert_eq!(
            bad.sanitized(),
            PlayfieldPerspective {
                enabled: true,
                tilt_deg: DEFAULT_TILT_DEG,
                lane_cover: MIN_LANE_COVER,
                scene_scale: DEFAULT_SCENE_SCALE,
            }
        );
        let high = PlayfieldPerspective {
            enabled: false,
            tilt_deg: 120.0,
            lane_cover: 9.0,
            scene_scale: 9.0,
        }
        .sanitized();
        assert_eq!(high.tilt_deg, MAX_TILT_DEG);
        assert_eq!(high.lane_cover, MAX_LANE_COVER);
        assert_eq!(high.scene_scale, MAX_SCENE_SCALE);
        let low = PlayfieldPerspective {
            enabled: false,
            tilt_deg: -5.0,
            lane_cover: -1.0,
            scene_scale: 0.01,
        }
        .sanitized();
        assert_eq!(low.tilt_deg, MIN_TILT_DEG);
        assert_eq!(low.lane_cover, MIN_LANE_COVER);
        assert_eq!(low.scene_scale, MIN_SCENE_SCALE);

        assert!(!defaults.is_tilted(1600, 720));
        let enabled = PlayfieldPerspective {
            enabled: true,
            ..defaults
        };
        assert!(enabled.is_tilted(1600, 720));
        assert!(!enabled.is_tilted(720, 1600));
        assert!(!enabled.is_tilted(720, 720));
        assert!(!PlayfieldPerspective {
            tilt_deg: 0.5,
            ..enabled
        }
        .is_tilted(1600, 720));
        assert!(PlayfieldPerspective {
            tilt_deg: 0.51,
            ..enabled
        }
        .is_tilted(1600, 720));
        assert!(PlayfieldPerspective {
            tilt_deg: f32::NAN,
            ..enabled
        }
        .is_tilted(1600, 720));
    }

    #[test]
    fn flat_projection_matches_legacy_2d_mapping() {
        let cases = [
            (768u32, 1360u32, Fit::Letterbox, 1u32),
            (768, 1360, Fit::WidthFirst, 1),
            (384, 680, Fit::Letterbox, 1),
            (384, 680, Fit::WidthFirst, 1),
            (1080, 2340, Fit::WidthFirst, 3),
            (1080, 2340, Fit::Letterbox, 3),
            (1600, 1360, Fit::Letterbox, 3),
            (1024, 600, Fit::Letterbox, 2),
        ];
        for (width, height, fit, stride) in cases {
            let view = flat_view(width, height, fit);
            let proj = view.projection();
            assert_eq!(proj, PlayfieldProjection::from_view(&view));
            assert!(!proj.is_perspective);
            assert_eq!(proj.tilt_deg, 0.0);
            assert_eq!(proj.upright_squash_y, 1.0);
            assert_eq!(proj.far_horizon_logical_y, BORDER_TOP);

            let (scale, offset) = view_transform_fit(width, height, fit);
            assert_eq!(proj.homography[0], [scale[0], 0.0, offset[0]]);
            assert_eq!(proj.homography[1], [0.0, scale[1], offset[1]]);
            assert_eq!(proj.homography[2], [0.0, 0.0, 1.0]);

            for &lx in &[0.0, 123.5, 384.0, 767.0] {
                for &ly in &[0.0, 204.0, 680.0, 1098.0, 1359.0] {
                    let ndc = proj.logical_to_ndc(lx, ly).unwrap();
                    assert_close(ndc[0], lx * scale[0] + offset[0], 1e-5);
                    assert_close(ndc[1], ly * scale[1] + offset[1], 1e-5);
                    let pixel = proj.logical_to_pixel(lx, ly).unwrap();
                    assert_close(pixel[0], (ndc[0] + 1.0) * 0.5 * width as f32, 1e-2);
                    assert_close(pixel[1], (1.0 - ndc[1]) * 0.5 * height as f32, 1e-2);
                }
            }

            let mut px = 0u32;
            while px < width {
                let mut py = 0u32;
                while py < height {
                    let x = px as f32 + 0.5;
                    let y = py as f32 + 0.5;
                    assert_eq!(
                        proj.pixel_to_logical(x, y),
                        playfield_to_logical_fit(x, y, width, height, fit),
                        "pixel_to_logical mismatch at ({x}, {y}) for {width}x{height} {fit:?}"
                    );
                    assert_eq!(
                        proj.pixel_to_logical_clamped(x, y),
                        playfield_to_logical_clamped_fit(x, y, width, height, fit),
                        "clamped mismatch at ({x}, {y}) for {width}x{height} {fit:?}"
                    );
                    py += stride;
                }
                px += stride;
            }
            assert_eq!(proj.scissor_rect(), playfield_rect_fit(width, height, fit));
        }
    }

    #[test]
    fn landscape_width_first_falls_back_to_letterbox_and_keeps_both_lines_visible() {
        let view = flat_view(1600, 720, Fit::WidthFirst);
        let proj = view.projection();
        let letterbox = flat_view(1600, 720, Fit::Letterbox).projection();
        assert_eq!(proj, letterbox);
        assert!(!proj.is_perspective);
        let (scale, offset) = view_transform_fit(1600, 720, Fit::Letterbox);
        assert_eq!(proj.homography[0], [scale[0], 0.0, offset[0]]);
        assert_eq!(proj.homography[1], [0.0, scale[1], offset[1]]);
        assert_eq!(
            proj.scissor_rect(),
            playfield_rect_fit(1600, 720, Fit::Letterbox)
        );

        let line_2p = proj
            .logical_to_pixel(384.0, rbsim::geometry::LINE_2P as f32)
            .unwrap();
        let line_1p = proj.logical_to_pixel(384.0, LINE_1P).unwrap();
        assert!(line_2p[1] > 0.0 && line_2p[1] < 720.0);
        assert!(line_1p[1] > 0.0 && line_1p[1] < 720.0);
        assert_close(line_1p[1], 1098.0 * (720.0 / 1360.0), 1e-2);
        let panel = proj.scissor_rect();
        assert_eq!(panel.1, 0);
        assert_eq!(panel.3, 720);
        assert!(panel.2 < 1600);

        // Landscape 2D scene_scale zooms the centred letterbox panel about the screen centre.
        let zoomed = PlayfieldView {
            width: 1600,
            height: 720,
            fit: Fit::WidthFirst,
            perspective: PlayfieldPerspective {
                scene_scale: 1.25,
                ..PlayfieldPerspective::default()
            },
        }
        .projection();
        let center = zoomed.logical_to_pixel(384.0, 680.0).unwrap();
        // logical (384, 680) is the panel centre, which maps to the screen centre.
        assert_close(center[0], 800.0, 1e-2);
        assert_close(center[1], 360.0, 1e-2);
        let left = zoomed.logical_to_pixel(0.0, 680.0).unwrap();
        let right = zoomed.logical_to_pixel(PLAY_W, 680.0).unwrap();
        let base_left = proj.logical_to_pixel(0.0, 680.0).unwrap();
        let base_right = proj.logical_to_pixel(PLAY_W, 680.0).unwrap();
        assert_close(
            right[0] - left[0],
            (base_right[0] - base_left[0]) * 1.25,
            1e-2,
        );
        assert_eq!(zoomed.pixel_to_logical(800.0, 360.0), Some((384, 680)));

        // Portrait ignores scene_scale and keeps the legacy WidthFirst transform untouched.
        let portrait_plain = flat_view(1080, 2340, Fit::WidthFirst).projection();
        let portrait_scaled = PlayfieldView {
            width: 1080,
            height: 2340,
            fit: Fit::WidthFirst,
            perspective: PlayfieldPerspective {
                enabled: true,
                scene_scale: 1.25,
                ..PlayfieldPerspective::default()
            },
        }
        .projection();
        assert_eq!(portrait_scaled, portrait_plain);
    }

    #[test]
    fn default_tilted_projection_matches_reference_geometry() {
        let proj = tilted_view(1600, 720, 45.0, 1.0).projection();
        assert!(proj.is_perspective);
        assert_eq!(proj.tilt_deg, 45.0);
        assert_eq!(proj.scissor_rect(), (0, 0, 1600, 720));

        let judge = proj.logical_to_pixel(384.0, LINE_1P).unwrap();
        assert_close(judge[0], 800.0, 1e-3);
        assert_close(judge[1], 0.79 * 720.0, 1e-3);

        let left = proj.logical_to_pixel(0.0, LINE_1P).unwrap();
        let right = proj.logical_to_pixel(PLAY_W, LINE_1P).unwrap();
        assert_close(left[0], 800.0 - 504.0, 1e-2);
        assert_close(right[0], 800.0 + 504.0, 1e-2);
        let line_width = right[0] - left[0];
        assert_close(line_width, 1008.0, 0.1);
        assert_close(line_width / 1600.0, 0.63, 1e-4);

        // Outer lane slope |dx/dy| = tan(45 deg) / CAMERA_D = 0.83333.
        let left_aux = proj.logical_to_pixel(0.0, 871.0).unwrap();
        let left_slope = ((left[0] - left_aux[0]) / (left[1] - left_aux[1])).abs();
        assert_close(left_slope, 0.8333333, 1e-3);
        let right_aux = proj.logical_to_pixel(PLAY_W, 871.0).unwrap();
        let right_slope = ((right[0] - right_aux[0]) / (right[1] - right_aux[1])).abs();
        assert_close(right_slope, 0.8333333, 1e-3);

        let aux = proj.logical_to_pixel(384.0, 871.0).unwrap();
        assert_close(aux[1] / 720.0, 0.573, 0.001);
        let bottom = proj.logical_to_pixel(384.0, 1222.0).unwrap();
        assert_close(bottom[1] / 720.0, 0.987, 0.001);
        let top = proj.logical_to_pixel(384.0, BORDER_TOP).unwrap();
        assert!(top[1] > 0.0 && top[1] < bottom[1]);

        // Vanishing point limit is -5% H as the logical field goes to infinity.
        let far = proj.logical_to_pixel(384.0, -1.0e7).unwrap();
        assert_close(far[1] / 720.0, -0.05, 1e-3);
        assert_eq!(proj.far_horizon_logical_y, -3000.0);

        let expected_squash = 1.0 - 0.20 * (1.0 - 45.0f32.to_radians().cos());
        assert_close(proj.upright_squash_y, expected_squash, 1e-5);
        assert!((proj.upright_squash_y - 0.94).abs() < 0.01);
    }

    #[test]
    fn standard_aspect_ratios_keep_the_judge_line_inside_the_screen() {
        for (width, height) in [(1920u32, 1080u32), (1024, 768), (1600, 720)] {
            let proj = tilted_view(width, height, 45.0, 1.0).projection();
            let left = proj.logical_to_pixel(0.0, LINE_1P).unwrap();
            let right = proj.logical_to_pixel(PLAY_W, LINE_1P).unwrap();
            let center = proj.logical_to_pixel(384.0, LINE_1P).unwrap();
            assert!(left[0] >= 0.0, "left edge {left:?} on {width}x{height}");
            assert!(
                right[0] <= width as f32,
                "right edge {right:?} on {width}x{height}"
            );
            assert_close(center[0], width as f32 * 0.5, 1e-2);
            assert_close(center[1], 0.79 * height as f32, 1e-2);
            assert!(right[0] - left[0] <= width as f32);
        }
        let widescreen = tilted_view(1920, 1080, 45.0, 1.0).projection();
        let left = widescreen.logical_to_pixel(0.0, LINE_1P).unwrap();
        let right = widescreen.logical_to_pixel(PLAY_W, LINE_1P).unwrap();
        assert_close(right[0] - left[0], 1.40 * 1080.0, 0.1);
    }

    #[test]
    fn scene_scale_and_tilt_sanitization_shape_the_tilted_projection() {
        let base = tilted_view(1600, 720, 45.0, 1.0).projection();
        let zoomed = tilted_view(1600, 720, 45.0, 1.25).projection();
        let base_left = base.logical_to_pixel(0.0, LINE_1P).unwrap();
        let base_right = base.logical_to_pixel(PLAY_W, LINE_1P).unwrap();
        let left = zoomed.logical_to_pixel(0.0, LINE_1P).unwrap();
        let right = zoomed.logical_to_pixel(PLAY_W, LINE_1P).unwrap();
        assert_close(
            right[0] - left[0],
            (base_right[0] - base_left[0]) * 1.25,
            0.1,
        );

        // Below GUARD_RELEASE_DEG the small-tilt guard is fixed at scene_scale = 1.0, so
        // scene_scale must still scale the projected judgement line proportionally.
        let low_base = tilted_view(1600, 720, 20.0, 1.0).projection();
        let low_zoomed = tilted_view(1600, 720, 20.0, 1.25).projection();
        let low_base_left = low_base.logical_to_pixel(0.0, LINE_1P).unwrap();
        let low_base_right = low_base.logical_to_pixel(PLAY_W, LINE_1P).unwrap();
        let low_left = low_zoomed.logical_to_pixel(0.0, LINE_1P).unwrap();
        let low_right = low_zoomed.logical_to_pixel(PLAY_W, LINE_1P).unwrap();
        assert_close(
            low_right[0] - low_left[0],
            (low_base_right[0] - low_base_left[0]) * 1.25,
            1e-3,
        );
        assert_close(
            zoomed.logical_to_pixel(384.0, LINE_1P).unwrap()[1],
            568.8,
            1e-3,
        );
        assert_close(base.upright_squash_y, zoomed.upright_squash_y, 1e-6);

        let clamped = PlayfieldView {
            width: 1600,
            height: 720,
            fit: Fit::Letterbox,
            perspective: PlayfieldPerspective {
                enabled: true,
                tilt_deg: 90.0,
                lane_cover: 9.0,
                scene_scale: f32::INFINITY,
            },
        }
        .projection();
        // Inf scene_scale falls back to 1.0 and tilt clamps to 60 degrees.
        assert_eq!(clamped.tilt_deg, 60.0);
        let sixty = tilted_view(1600, 720, 60.0, 1.0).projection();
        assert_eq!(clamped, sixty);
        assert_close(clamped.upright_squash_y, 0.9, 1e-5);
    }

    #[test]
    fn tilted_projection_round_trips_through_pixels() {
        let mut lx_values: Vec<i32> = (0..PLAY_W as i32).step_by(64).collect();
        lx_values.push(PLAY_W as i32 - 1);
        let mut ly_values: Vec<i32> = (0..PLAY_H as i32).step_by(80).collect();
        ly_values.push(PLAY_H as i32 - 1);

        for (width, height) in [(1600u32, 720u32), (1920, 1080), (1024, 768)] {
            for tilt in [0.6f32, 10.0, 30.0, 45.0, 60.0] {
                for scene_scale in [0.5f32, 1.0, 1.25] {
                    let proj = tilted_view(width, height, tilt, scene_scale).projection();
                    for &lx in &lx_values {
                        for &ly in &ly_values {
                            let pixel = proj.logical_to_pixel(lx as f32, ly as f32).unwrap();
                            let (fx, fy) = proj
                                .pixel_to_logical_f32(pixel[0], pixel[1])
                                .unwrap_or_else(|| {
                                    panic!("no inverse at ({lx}, {ly}) {tilt} {scene_scale}")
                                });
                            assert!(
                                (fx - lx as f32).abs() < 1e-3,
                                "x float error at ({lx}, {ly}) tilt {tilt} scale {scene_scale} on {width}x{height}: {fx}"
                            );
                            assert!(
                                (fy - ly as f32).abs() < 1e-3,
                                "y float error at ({lx}, {ly}) tilt {tilt} scale {scene_scale} on {width}x{height}: {fy}"
                            );
                            let back = proj.pixel_to_logical(pixel[0], pixel[1]).unwrap_or_else(|| {
                                panic!("integer round trip missing at ({lx}, {ly}) tilt {tilt} scale {scene_scale} on {width}x{height}")
                            });
                            assert!((back.0 - lx).abs() <= 1, "back={back:?} from ({lx}, {ly})");
                            assert!((back.1 - ly).abs() <= 1, "back={back:?} from ({lx}, {ly})");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn tilted_inverse_accepts_rows_below_judge_line_and_clamps_horizon_touches() {
        let low_tilt = tilted_view(1600, 720, 10.0, 1.0).projection();
        let below_border_y = 1300.0f32;
        let pixel = low_tilt.logical_to_pixel(384.0, below_border_y).unwrap();
        assert!(pixel[1] < 720.0);
        assert!(below_border_y > BORDER_BOTTOM);
        assert_eq!(
            low_tilt.pixel_to_logical(pixel[0], pixel[1]),
            Some((384, 1300))
        );
        let edge = low_tilt.pixel_to_logical(800.0, 719.0).unwrap();
        assert!(edge.1 > BORDER_BOTTOM as i32 && edge.1 < PLAY_H as i32);

        let tilted = tilted_view(1600, 720, 45.0, 1.0).projection();
        // py = -100 is above the -36px vanishing line.
        assert_eq!(tilted.pixel_to_logical(800.0, -100.0), None);
        assert_eq!(tilted.pixel_to_logical_clamped(100.0, -100.0), (0, 0));
        assert_eq!(tilted.pixel_to_logical_clamped(1500.0, -100.0), (767, 0));
        assert_eq!(tilted.pixel_to_logical_clamped(800.0, -100.0), (767, 0));

        let inside = tilted.pixel_to_logical(800.0, 400.0).unwrap();
        assert_eq!(tilted.pixel_to_logical_clamped(800.0, 400.0), inside);
        let left_drag = tilted.pixel_to_logical_clamped(-400.0, 400.0);
        let right_drag = tilted.pixel_to_logical_clamped(2400.0, 400.0);
        assert_eq!(left_drag.0, 0);
        assert_eq!(right_drag.0, 767);
        assert_eq!(left_drag.1, inside.1);
        assert_eq!(right_drag.1, inside.1);
        assert_eq!(tilted.pixel_to_logical_clamped(800.0, 5000.0).1, 1359);
    }

    #[test]
    fn tilt_guard_is_continuous_and_monotonic_from_zero_to_sixty() {
        let mut previous_width: Option<f32> = None;
        let mut max_width_step = 0.0f32;
        let mut previous_top: Option<f32> = None;
        let mut max_top_step = 0.0f32;
        for i in 0..=600 {
            let tilt = i as f32 * 0.1;
            let proj = tilted_view(1600, 720, tilt, 1.0).projection();
            let left = proj.logical_to_pixel(0.0, LINE_1P).unwrap();
            let right = proj.logical_to_pixel(PLAY_W, LINE_1P).unwrap();
            let judge_width = right[0] - left[0];
            if let Some(prev) = previous_width {
                assert!(
                    judge_width + 1e-3 >= prev,
                    "judge width decreased at tilt {tilt}: {judge_width} < {prev}"
                );
                max_width_step = max_width_step.max(judge_width - prev);
            }
            previous_width = Some(judge_width);

            if proj.is_perspective {
                let judge = proj.logical_to_pixel(384.0, LINE_1P).unwrap();
                assert_close(judge[1], 0.79 * 720.0, 0.1);
                let top = proj.logical_to_pixel(384.0, BORDER_TOP).unwrap();
                assert!(
                    top[1] >= 0.04 * 720.0 - 0.5,
                    "BORDER_TOP left the top strip at tilt {tilt}: {}",
                    top[1]
                );
                if let Some(prev) = previous_top {
                    max_top_step = max_top_step.max((top[1] - prev).abs());
                }
                previous_top = Some(top[1]);
            }
        }
        assert!(
            max_width_step < 10.0,
            "judge width jumped by {max_width_step}px"
        );
        assert!(max_top_step < 10.0, "top border jumped by {max_top_step}px");
    }

    #[test]
    fn far_horizon_and_logical_scale_cover_the_tilted_track() {
        let at_45 = tilted_view(1600, 720, 45.0, 1.0).projection();
        assert_eq!(at_45.far_horizon_logical_y, -3000.0);
        let at_35 = tilted_view(1600, 720, 35.0, 1.0).projection();
        let horizon = at_35.far_horizon_logical_y;
        assert!(
            horizon > -3000.0 && horizon < BORDER_TOP,
            "horizon {horizon}"
        );
        let top_pixel = at_35.logical_to_pixel(384.0, horizon).unwrap();
        assert!(
            top_pixel[1].abs() < 0.5,
            "horizon row projects to {}",
            top_pixel[1]
        );
        let at_60 = tilted_view(1600, 720, 60.0, 1.0).projection();
        assert_eq!(at_60.far_horizon_logical_y, -3000.0);

        // Horizontal physical pixels per logical pixel decreases with distance.
        let judge_scale = at_45.logical_scale_at(LINE_1P);
        assert_close(judge_scale, 504.0 / 384.0, 1e-4);
        let aux_scale = at_45.logical_scale_at(871.0);
        let top_scale = at_45.logical_scale_at(BORDER_TOP);
        assert!(judge_scale > aux_scale && aux_scale > top_scale && top_scale > 0.0);
        let far_scale = tilted_view(1600, 720, 45.0, 1.0)
            .projection()
            .logical_scale_at(-1.0e7);
        assert!((0.0..1e-3).contains(&far_scale));

        let flat = flat_view(1080, 2340, Fit::WidthFirst).projection();
        assert_eq!(flat.far_horizon_logical_y, BORDER_TOP);
        assert_eq!(
            flat.logical_scale_at(680.0),
            fit_scale_offsets(1080, 2340, Fit::WidthFirst).0
        );
        assert_close(flat.logical_scale_at(680.0), 1080.0 / 768.0, 1e-4);
    }

    #[test]
    fn homography_and_inverse_are_consistent() {
        let flat = flat_view(1600, 1360, Fit::Letterbox).projection();
        let sx = flat.homography[0][0];
        let sy = flat.homography[1][1];
        let tx = flat.homography[0][2];
        let ty = flat.homography[1][2];
        assert_close(flat.inv_homography[0][0], 1.0 / sx, 1e-4);
        assert_close(flat.inv_homography[0][2], -tx / sx, 1e-6);
        assert_close(flat.inv_homography[1][1], 1.0 / sy, 1e-4);
        assert_close(flat.inv_homography[1][2], -ty / sy, 1e-6);
        assert_eq!(flat.inv_homography[2], [0.0, 0.0, 1.0]);

        let tilted = tilted_view(1600, 720, 45.0, 1.0).projection();
        for &(lx, ly) in &[
            (0.0, 0.0),
            (384.0, 1098.0),
            (767.0, 1359.0),
            (100.5, 500.25),
        ] {
            let m = &tilted.homography;
            let cx = m[0][0] * lx + m[0][1] * ly + m[0][2];
            let cy = m[1][0] * lx + m[1][1] * ly + m[1][2];
            let cw = m[2][0] * lx + m[2][1] * ly + m[2][2];
            let nx = cx / cw;
            let ny = cy / cw;
            let inv = &tilted.inv_homography;
            let hx = inv[0][0] * nx + inv[0][1] * ny + inv[0][2];
            let hy = inv[1][0] * nx + inv[1][1] * ny + inv[1][2];
            let k = inv[2][0] * nx + inv[2][1] * ny + inv[2][2];
            assert_close(hx / k, lx, 1e-2);
            assert_close(hy / k, ly, 1e-2);
        }
    }
}
