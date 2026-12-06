//! Timeline evaluation. Semantics follow `docs/anim-format.md` §3: per-step single-frame advance,
//! orphan tags, independent clip clocks and missing-field inheritance on update.
//!
//! Evidence discipline: the evaluator mirrors the behaviour model of the public-domain reference
//! implementation cross-checked against this game's data; items not yet REA-confirmed at source
//! level are marked UNVERIFIED in comments and tracked in the knowledge ledger.

use crate::bytecode::{decode, Action};
use crate::ir::{FrameRow, IrTag, PlaceObject, Scene};
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use crate::projection::Camera;
pub use crate::projection::Matrix;

/// A character that a `place_object` can instantiate: a leaf shape or a nested timeline.
#[derive(Debug)]
pub enum Character {
    Shape {
        shape_id: u16,
        /// Local-space bounding box (left, right, top, bottom) from the geo data.
        bbox: [f32; 4],
    },
    Sprite {
        sprite_id: u16,
        frames: Rc<Vec<FrameRow>>,
        labels: Rc<BTreeMap<String, u16>>,
        tags: Rc<Vec<IrTag>>,
        /// Anchor: centre of the first-frame content bounding box (data-verified semantics).
        anchor: [f32; 2],
    },
    /// Imported engine built-in (aeplib tag 2) — a no-render placeholder in gameplay scenes.
    Dummy,
}

impl Character {
    pub fn anchor(&self) -> [f32; 2] {
        match self {
            Character::Shape { bbox, .. } => [(bbox[0] + bbox[1]) / 2.0, (bbox[2] + bbox[3]) / 2.0],
            Character::Sprite { anchor, .. } => *anchor,
            Character::Dummy => [0.0, 0.0],
        }
    }
}

/// One instantiated object on a clip's display list.
#[derive(Debug, Clone, PartialEq)]
pub struct PlacedObject {
    pub object_id: u16,
    pub character_id: u16,
    pub movie_name: Option<String>,
    pub placed_frame: u32,
    pub properties: AepProperties,
    pub depth: u16,
    pub matrix: Matrix,
    depth_axis: [f32; 3],
    pub rotation_origin: Option<Vec<f32>>,
    pub projection: String,
    pub mult_color: [f32; 4],
    pub add_color: [f32; 4],
    pub blend: u8,
    pub visible: bool,
    pub kind: PlacedKind,
}

#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct AepProperties {
    pub set_frame: Option<i32>,
    pub rect_mask: Option<[f32; 4]>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum PlacedKind {
    Shape { shape_id: u16 },
    Clip(Box<ClipInstance>),
    Dummy,
}

/// A sprite (or root scene) instance under evaluation.
#[derive(Debug, Clone)]
pub struct ClipInstance {
    pub frames: Rc<Vec<FrameRow>>,
    pub labels: Rc<BTreeMap<String, u16>>,
    pub tags: Rc<Vec<IrTag>>,
    pub frame: u32,
    pub playing: bool,
    pub requested_frame: Option<u32>,
    /// A deep label seek aligns the children attached at the destination frame.
    deep_seek: bool,
    /// Tag indices not yet executed; seed with every index and consume as frames run.
    pub unplayed_tags: BTreeSet<u32>,
    pub placed: Vec<PlacedObject>,
    cameras: BTreeMap<u16, Camera>,
    pub is_root: bool,
    pub properties: AepProperties,
    /// Script-defined integer fields belong to this particular movie instance.
    pub integer_members: BTreeMap<String, i32>,
    parent_playing: Option<PlayCommand>,
}

// A checkpoint of an instance shares the immutable definitions with its source.
// Comparing the complete mutable state also detects active child timelines
// under a stopped parent and members that survive a root rewind.
impl PartialEq for ClipInstance {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.tags, &other.tags)
            && Rc::ptr_eq(&self.frames, &other.frames)
            && Rc::ptr_eq(&self.labels, &other.labels)
            && self.frame == other.frame
            && self.playing == other.playing
            && self.requested_frame == other.requested_frame
            && self.deep_seek == other.deep_seek
            && self.placed == other.placed
            && self.cameras == other.cameras
            && self.properties == other.properties
            && self.integer_members == other.integer_members
            && self.parent_playing == other.parent_playing
            && self.is_root == other.is_root
            && self.unplayed_tags == other.unplayed_tags
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum PlayCommand {
    Set(bool),
    Deep(bool),
}

#[derive(Debug, Clone, PartialEq)]
pub enum EvalError {
    UpdateTargetMissing { object_id: u16, depth: u16 },
    UnknownCharacter(u16),
    UnsupportedOpcode(u8),
    UnsupportedBlend(u8),
    BytecodeUnsupported(&'static str),
    ShapeMissing(u16),
    DataError(String),
}

impl std::fmt::Display for EvalError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            EvalError::UpdateTargetMissing { object_id, depth } => {
                write!(
                    f,
                    "update targets missing object {object_id} at depth {depth}"
                )
            }
            EvalError::UnknownCharacter(id) => write!(f, "place references unknown character {id}"),
            EvalError::UnsupportedOpcode(op) => write!(f, "unsupported AP2 opcode {op:#04x}"),
            EvalError::UnsupportedBlend(b) => write!(f, "unsupported blend mode {b}"),
            EvalError::BytecodeUnsupported(what) => write!(f, "unsupported bytecode: {what}"),
            EvalError::ShapeMissing(id) => write!(f, "geo shape {id} missing"),
            EvalError::DataError(msg) => write!(f, "ir data error: {msg}"),
        }
    }
}

impl std::error::Error for EvalError {}

/// A scene instantiated for evaluation. Owns the character registry resolved from the scene's
/// tags plus the root clip.
pub struct SceneInstance {
    pub registry: BTreeMap<u16, Character>,
    pub root: ClipInstance,
}

impl SceneInstance {
    /// Build the character registry by scanning all define tags (root + nested, recursively),
    /// computing sprite anchors from first-frame content bounds (data-verified centre-pivot
    /// semantics). Imported ids resolve to `Character::Dummy`.
    pub fn new(scene: &Scene) -> Result<Self, EvalError> {
        let mut registry = BTreeMap::new();
        for (key, import) in &scene.imported_tags {
            let id = key
                .parse()
                .map_err(|_| EvalError::DataError(format!("invalid import id {key}")))?;
            if import.as_slice() != ["aeplib", "aeplib"] {
                return Err(EvalError::DataError(format!(
                    "unresolved import {import:?}"
                )));
            }
            registry.insert(id, Character::Dummy);
        }
        validate_timeline(&scene.frames, &scene.tags, &scene.labels)?;
        register_characters(&scene.tags, scene, &mut registry)?;
        let frames = Rc::new(scene.frames.clone());
        let tags = Rc::new(scene.tags.clone());
        let labels = Rc::new(scene.labels.clone());
        let root = ClipInstance::new(frames, labels, tags, true);
        Ok(SceneInstance { registry, root })
    }

    /// Advance every clip in the tree by one step, mirroring the arcade's per-display-step
    /// frame advance. Errors abort the step (unknown data must never silently pass, F12).
    pub fn step(&mut self) -> Result<(), EvalError> {
        let registry = &self.registry;
        step_clip(&mut self.root, registry)
    }

    pub fn frame(&self) -> u32 {
        self.root.frame
    }
}

impl ClipInstance {
    /// A named attachment and a shape at the same depth see the same camera.
    pub fn placement_matrix(&self, obj: &PlacedObject) -> Matrix {
        if obj.projection == "perspective" {
            self.cameras
                .range(..=obj.depth)
                .next_back()
                .map_or(obj.matrix, |(_, camera)| {
                    camera.project(obj.matrix, obj.depth_axis)
                })
        } else {
            obj.matrix
        }
    }

    pub fn new(
        frames: Rc<Vec<FrameRow>>,
        labels: Rc<BTreeMap<String, u16>>,
        tags: Rc<Vec<IrTag>>,
        is_root: bool,
    ) -> Self {
        let unplayed_tags = tags.iter().map(|t| t.index()).collect();
        ClipInstance {
            frames,
            labels,
            tags,
            frame: 0,
            playing: true,
            requested_frame: None,
            deep_seek: false,
            unplayed_tags,
            placed: Vec::new(),
            cameras: BTreeMap::new(),
            is_root,
            properties: AepProperties::default(),
            integer_members: BTreeMap::new(),
            parent_playing: None,
        }
    }

    pub fn total_frames(&self) -> u32 {
        self.frames.len() as u32
    }

    pub fn finished(&self) -> bool {
        self.frame >= self.total_frames()
    }

    pub fn goto_label(&mut self, label: &str, deep: bool) -> Result<(), EvalError> {
        let target = self
            .labels
            .get(label)
            .ok_or_else(|| EvalError::DataError(format!("missing frame label {label}")))?;
        let frame = u32::from(*target) + 1;
        self.playing = true;
        self.requested_frame = Some(frame);
        self.deep_seek = deep;
        if !deep {
            sync_children(self, frame, false);
        }
        Ok(())
    }

    fn rewind(&mut self) {
        self.frame = 0;
        self.unplayed_tags = self.tags.iter().map(|t| t.index()).collect();
        self.placed.clear();
        self.cameras.clear();
    }
}

fn validate_timeline(
    frames: &[FrameRow],
    tags: &[IrTag],
    labels: &BTreeMap<String, u16>,
) -> Result<(), EvalError> {
    if frames.is_empty()
        || frames.len() > u16::MAX as usize
        || labels
            .values()
            .any(|frame| usize::from(*frame) >= frames.len())
        || frames.iter().any(|row| {
            row.start
                .checked_add(row.count)
                .is_none_or(|end| end as usize > tags.len())
        })
        || tags
            .iter()
            .enumerate()
            .any(|(index, tag)| tag.index() as usize != index)
    {
        return Err(EvalError::DataError("invalid timeline indices".into()));
    }
    Ok(())
}

fn register_characters(
    tags: &[IrTag],
    scene: &Scene,
    registry: &mut BTreeMap<u16, Character>,
) -> Result<(), EvalError> {
    for tag in tags {
        match tag {
            IrTag::Shape { shape_id, .. } => {
                if registry.contains_key(shape_id) {
                    return Err(EvalError::DataError(format!(
                        "duplicate character {shape_id}"
                    )));
                }
                let geo = scene
                    .shapes
                    .get(&shape_id.to_string())
                    .ok_or(EvalError::ShapeMissing(*shape_id))?;
                let bbox = geo.bounds.ok_or_else(|| {
                    EvalError::DataError(format!("shape {shape_id} has no bounds"))
                })?;
                registry.insert(
                    *shape_id,
                    Character::Shape {
                        shape_id: *shape_id,
                        bbox,
                    },
                );
            }
            IrTag::DefineSprite {
                sprite_id,
                frames,
                labels,
                tags: sub,
                ..
            } => {
                // Empty movie clips occur in result and tutorial layouts. They
                // remain addressable. The AFP player skips their frame rows and
                // treats lengths below two as static (0x1002f1a0 / 0x1002f048).
                if !(frames.is_empty() && sub.is_empty() && labels.is_empty()) {
                    validate_timeline(frames, sub, labels)?;
                }
                register_characters(sub, scene, registry)?;
                if registry.contains_key(sprite_id) {
                    return Err(EvalError::DataError(format!(
                        "duplicate character {sprite_id}"
                    )));
                }
                let anchor = sprite_anchor(sub, frames, registry);
                registry.insert(
                    *sprite_id,
                    Character::Sprite {
                        sprite_id: *sprite_id,
                        frames: Rc::new(frames.clone()),
                        labels: Rc::new(labels.clone()),
                        tags: Rc::new(sub.clone()),
                        anchor,
                    },
                );
            }
            IrTag::PlaceObject(place) => {
                if let Some(id) = place.source_tag_id {
                    if !registry.contains_key(&id) {
                        return Err(EvalError::UnknownCharacter(id));
                    }
                }
                if place.unhandled_flags != 0
                    || (place.matrix_parts.matrix3d && place.basis3d.is_none())
                {
                    return Err(EvalError::DataError("unsupported placement flags".into()));
                }
            }
            _ => {}
        }
    }
    Ok(())
}

/// Centre of the first-frame content bounding box, recursive over nested sprites.
/// Mirrors the data-verified rule: a sprite's anchor is the centre of its frame-0 content
/// bounds, where each child's contribution is its own bbox transformed by its placement
/// matrix around the child's centre pivot.
fn sprite_anchor(
    tags: &[IrTag],
    frames: &[FrameRow],
    registry: &BTreeMap<u16, Character>,
) -> [f32; 2] {
    match character_bbox_sprite(tags, frames, registry, 0) {
        Some(bb) => [(bb[0] + bb[1]) / 2.0, (bb[2] + bb[3]) / 2.0],
        None => [0.0, 0.0],
    }
}

/// Content bounding box of a character in its own local space. Sprites recurse through their
/// frame-0 placement records (updates applied in order, removals honoured); shapes use the geo
/// bounds. `depth` guards reference cycles (none exist in the corpus, but data is data).
fn character_bbox(
    ch: &Character,
    registry: &BTreeMap<u16, Character>,
    depth: u32,
) -> Option<[f32; 4]> {
    match ch {
        Character::Shape { bbox, .. } => Some(*bbox),
        Character::Sprite { tags, frames, .. } => {
            if depth > 8 {
                return None;
            }
            character_bbox_sprite(tags, frames, registry, depth + 1)
        }
        Character::Dummy => None,
    }
}

fn character_bbox_sprite(
    tags: &[IrTag],
    frames: &[FrameRow],
    registry: &BTreeMap<u16, Character>,
    depth: u32,
) -> Option<[f32; 4]> {
    if frames.is_empty() {
        return None;
    }
    let row = frames[0];
    let mut min_x = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    let mut any = false;
    // Frame-0 display list with update/remove semantics, in tag order.
    let mut placed: Vec<(u16, u16, u16, Matrix)> = Vec::new(); // (object_id, depth, src, matrix)
    for idx in row.start..row.start.saturating_add(row.count) {
        let Some(tag) = tags.iter().find(|t| t.index() == idx) else {
            continue;
        };
        match tag {
            IrTag::PlaceObject(place) => {
                let m = Matrix {
                    a: place.transform.a,
                    b: place.transform.b,
                    c: place.transform.c,
                    d: place.transform.d,
                    tx: place.transform.tx,
                    ty: place.transform.ty,
                    ..Matrix::IDENTITY
                };
                if let Some(src) = place.source_tag_id {
                    if place.update {
                        if let Some(rec) = placed
                            .iter_mut()
                            .rev()
                            .find(|r| r.0 == place.object_id && r.1 == place.depth)
                        {
                            rec.2 = src;
                            rec.3 = m;
                        } else {
                            placed.push((place.object_id, place.depth, src, m));
                        }
                    } else {
                        placed.push((place.object_id, place.depth, src, m));
                    }
                } else if place.update {
                    if let Some(rec) = placed
                        .iter_mut()
                        .rev()
                        .find(|r| r.0 == place.object_id && r.1 == place.depth)
                    {
                        rec.3 = m;
                    }
                }
            }
            IrTag::RemoveObject {
                object_id, depth, ..
            } => {
                if *object_id == 0 {
                    if let Some(pos) = placed.iter().rposition(|r| r.1 == *depth) {
                        placed.remove(pos);
                    }
                } else {
                    placed.retain(|r| !(r.0 == *object_id && r.1 == *depth));
                }
            }
            _ => {}
        }
    }
    for (_, _, src, m) in &placed {
        let Some(ch) = registry.get(src) else {
            continue;
        };
        let Some(bb) = character_bbox(ch, registry, depth) else {
            continue;
        };
        // The translation targets the child's bbox centre: shift content so the centre is at
        // the origin, then apply the placement matrix.
        let cx = (bb[0] + bb[1]) / 2.0;
        let cy = (bb[2] + bb[3]) / 2.0;
        for &(px, py) in &[
            (bb[0], bb[2]),
            (bb[1], bb[2]),
            (bb[0], bb[3]),
            (bb[1], bb[3]),
        ] {
            let (wx, wy) = m.apply(px - cx, py - cy);
            min_x = min_x.min(wx);
            max_x = max_x.max(wx);
            min_y = min_y.min(wy);
            max_y = max_y.max(wy);
            any = true;
        }
    }
    if !any {
        return None;
    }
    Some([min_x, max_x, min_y, max_y])
}

/// Advance one clip (and, depth-first, its child clips) by one step.
fn step_clip(
    clip: &mut ClipInstance,
    registry: &BTreeMap<u16, Character>,
) -> Result<(), EvalError> {
    let total = clip.total_frames();
    if clip.requested_frame.is_none() && clip.playing && total > 0 {
        // K134, libafp 0x1002e924: a running multi-frame child wraps
        // independently of its parent's clock. A one-frame timeline stays
        // instantiated, so its children can continue to advance.
        if total > 1 && clip.finished() {
            clip.rewind();
        }
        clip.requested_frame = Some((clip.frame + 1).min(total));
    }
    let mut visited = BTreeSet::new();
    while let Some(target) = clip.requested_frame.take() {
        let deep = std::mem::take(&mut clip.deep_seek);
        if target == clip.frame {
            if deep {
                sync_children(clip, target, true);
            }
            break;
        }
        if target == 0 || target > total || !visited.insert(target) {
            return Err(EvalError::DataError(format!(
                "invalid or cyclic frame request {target}"
            )));
        }
        if target < clip.frame {
            clip.rewind();
        }
        while clip.frame < target {
            clip.frame += 1;
            execute_frame(clip, registry, clip.frame == target)?;
        }
        // libafp 0x1002f040 applies the parent's frame tags before traversing
        // its display list. A backward seek can recreate the entire subtree.
        if deep {
            sync_children(clip, target, true);
        }
    }
    for index in 0..clip.placed.len() {
        let obj = &mut clip.placed[index];
        if let PlacedKind::Clip(child) = &mut obj.kind {
            step_clip(child, registry)?;
            if let Some(command) = child.parent_playing.take() {
                if obj.movie_name.as_deref() == Some("aep_dummy") {
                    match command {
                        PlayCommand::Set(playing) => clip.playing = playing,
                        PlayCommand::Deep(playing) => set_tree_playing(clip, playing),
                    }
                }
            }
        }
    }
    Ok(())
}

/// Execute the tags of the frame about to be shown: the frame row interval plus orphan tags
/// (unplayed indices earlier than the interval, typically character definitions).
fn execute_frame(
    clip: &mut ClipInstance,
    registry: &BTreeMap<u16, Character>,
    run_actions: bool,
) -> Result<(), EvalError> {
    let frame_index = clip.frame - 1;
    let Some(row) = clip.frames.get(frame_index as usize).copied() else {
        return Ok(());
    };
    let mut indices: Vec<u32> = clip
        .unplayed_tags
        .iter()
        .copied()
        .filter(|&i| i < row.start)
        .collect();
    for idx in row.start..row.start.saturating_add(row.count) {
        indices.push(idx);
    }
    indices.sort_unstable();
    indices.dedup();

    let tags = Rc::clone(&clip.tags);
    for idx in indices {
        clip.unplayed_tags.remove(&idx);
        let Some(tag) = tags.get(idx as usize) else {
            return Err(EvalError::DataError(format!(
                "frame references missing tag {idx}"
            )));
        };
        if run_actions || !matches!(tag, IrTag::DoAction { .. }) {
            execute_tag(tag, clip, registry)?;
        }
    }
    Ok(())
}

fn execute_tag(
    tag: &IrTag,
    clip: &mut ClipInstance,
    registry: &BTreeMap<u16, Character>,
) -> Result<(), EvalError> {
    match tag {
        IrTag::Shape { .. } | IrTag::DefineSprite { .. } => Ok(()),
        IrTag::PlaceObject(place) => execute_place(place, clip, registry),
        IrTag::RemoveObject {
            object_id, depth, ..
        } => {
            execute_remove(*object_id, *depth, clip);
            Ok(())
        }
        IrTag::DoAction {
            bytecode_hex,
            constants,
            ..
        } => {
            for action in decode(bytecode_hex, constants)? {
                apply_action(clip, action)?;
            }
            Ok(())
        }
        IrTag::PlaceCamera {
            depth,
            position,
            focal_length,
            ..
        } => clip
            .cameras
            .entry(*depth)
            .or_default()
            .update(*position, *focal_length),
        IrTag::Unknown => Err(EvalError::DataError("unknown tag kind in stream".into())),
    }
}

fn execute_place(
    place: &PlaceObject,
    clip: &mut ClipInstance,
    registry: &BTreeMap<u16, Character>,
) -> Result<(), EvalError> {
    if let Some(blend) = place.blend {
        if !matches!(blend, 0..=3 | 5 | 6 | 8 | 9 | 13 | 70 | 75) {
            return Err(EvalError::UnsupportedBlend(blend));
        }
    }
    let new_matrix = Matrix {
        a: place.transform.a,
        b: place.transform.b,
        c: place.transform.c,
        d: place.transform.d,
        tx: place.transform.tx,
        ty: place.transform.ty,
        ..Matrix::IDENTITY
    };

    if place.update {
        let pos = clip
            .placed
            .iter()
            .rposition(|o| o.object_id == place.object_id && o.depth == place.depth);
        let Some(idx) = pos else {
            return Err(EvalError::UpdateTargetMissing {
                object_id: place.object_id,
                depth: place.depth,
            });
        };
        let obj = &mut clip.placed[idx];
        if place.has_transform {
            let parts = place.matrix_parts;
            if parts.scale || parts.scale_fine {
                obj.matrix.a = new_matrix.a;
                obj.matrix.d = new_matrix.d;
            }
            if parts.rotate || parts.rotate_fine {
                obj.matrix.b = new_matrix.b;
                obj.matrix.c = new_matrix.c;
            }
            if parts.translate {
                obj.matrix.tx = new_matrix.tx;
                obj.matrix.ty = new_matrix.ty;
            }
            if place.projection != "none" {
                obj.projection = place.projection.clone();
            }
        }
        if let Some(basis) = place.basis3d {
            obj.depth_axis[0] = basis[2];
            obj.depth_axis[1] = basis[5];
        }
        if place.matrix_parts.translate {
            obj.depth_axis[2] = place.transform.tz;
        }
        if place.has_color {
            // libafp 0x10044f00 initializes an identity transform and copies
            // all eight channels when flag 8 is set. The IR already expands
            // omitted multiplier/addend fields to one and zero (K144).
            obj.mult_color = place.mult_color;
            obj.add_color = place.add_color;
        }
        if place.has_blend {
            obj.blend = place.blend.unwrap_or(obj.blend);
        }
        if place.has_rotation_origin {
            obj.rotation_origin = place.rotation_origin.clone();
        }
        if let Some(src) = place.source_tag_id {
            let character = registry.get(&src).ok_or(EvalError::UnknownCharacter(src))?;
            if obj.character_id != src {
                obj.character_id = src;
                obj.properties = AepProperties::default();
                obj.placed_frame = clip.frame;
                obj.kind = instantiate(character);
            }
        }
        Ok(())
    } else {
        let src = place.source_tag_id.ok_or_else(|| {
            EvalError::DataError("place without source and without update".into())
        })?;
        let character = registry.get(&src).ok_or(EvalError::UnknownCharacter(src))?;
        let mut obj = PlacedObject {
            object_id: place.object_id,
            character_id: src,
            movie_name: place.movie_name.clone(),
            placed_frame: clip.frame,
            properties: AepProperties::default(),
            depth: place.depth,
            matrix: new_matrix,
            depth_axis: place.basis3d.map_or([0.0, 0.0, place.transform.tz], |b| {
                [b[2], b[5], place.transform.tz]
            }),
            rotation_origin: place.rotation_origin.clone(),
            projection: place.projection.clone(),
            mult_color: if place.has_color {
                place.mult_color
            } else {
                [1.0, 1.0, 1.0, 1.0]
            },
            add_color: if place.has_color {
                place.add_color
            } else {
                [0.0, 0.0, 0.0, 0.0]
            },
            blend: place.blend.unwrap_or(0),
            visible: true,
            kind: instantiate(character),
        };
        for trig in &place.triggers {
            if trig.event_flags != 1 {
                return Err(EvalError::BytecodeUnsupported("clip event type"));
            }
            for action in decode(&trig.bytecode_hex, &trig.constants)? {
                match &mut obj.kind {
                    PlacedKind::Clip(child) => apply_action(child, action)?,
                    _ => apply_property(&mut obj.properties, action)?,
                }
            }
        }
        clip.placed.push(obj);
        Ok(())
    }
}

fn execute_remove(object_id: u16, depth: u16, clip: &mut ClipInstance) {
    if object_id != 0 {
        clip.placed
            .retain(|o| !(o.object_id == object_id && o.depth == depth));
    } else if let Some(pos) = clip.placed.iter().rposition(|o| o.depth == depth) {
        clip.placed.remove(pos);
    }
}

fn apply_property(properties: &mut AepProperties, action: Action) -> Result<(), EvalError> {
    match action {
        Action::SetFrameProperty(frame) => properties.set_frame = Some(frame),
        Action::RectMask(mask) => properties.rect_mask = Some(mask),
        _ => return Err(EvalError::DataError("timeline action on leaf".into())),
    }
    Ok(())
}

fn aep_child(clip: &ClipInstance) -> bool {
    clip.placed
        .first()
        .and_then(|obj| obj.movie_name.as_deref())
        == Some("aep_dummy")
}

fn apply_action(clip: &mut ClipInstance, action: Action) -> Result<(), EvalError> {
    match action {
        Action::SetPlaying(playing) => clip.playing = playing,
        Action::AepPlaying(playing) => {
            clip.playing = playing;
            clip.parent_playing = Some(PlayCommand::Set(playing));
            for obj in &mut clip.placed {
                if let PlacedKind::Clip(child) = &mut obj.kind {
                    if aep_child(child) {
                        child.playing = playing;
                    }
                }
            }
        }
        Action::DeepPlaying(playing) => {
            // 0x100bdba0 targets the parent when invoked from aep_dummy.
            set_tree_playing(clip, playing);
            clip.parent_playing = Some(PlayCommand::Deep(playing));
        }
        Action::Goto { label, deep } => {
            clip.goto_label(&label, deep)?;
        }
        Action::ChildGoto {
            depth,
            frame,
            playing,
        } => {
            if let Some(child) = child_at_depth(clip, depth) {
                let total = child.total_frames();
                if total > 0 && frame > 0 {
                    child.playing = playing;
                    child.requested_frame = Some((frame as u32).min(total));
                    child.deep_seek = false;
                }
            }
        }
        Action::ChildMember { depth, name, value } => {
            if let Some(child) = child_at_depth(clip, depth) {
                child.integer_members.insert(name, value);
            }
        }
        other => apply_property(&mut clip.properties, other)?,
    }
    Ok(())
}

fn child_at_depth(clip: &mut ClipInstance, depth: u16) -> Option<&mut ClipInstance> {
    // At an occupied depth 0x1002c3a8 moves the old instance out of the slot.
    let obj = clip.placed.iter_mut().rfind(|obj| obj.depth == depth)?;
    match &mut obj.kind {
        PlacedKind::Clip(child) => Some(child),
        _ => None,
    }
}

fn set_tree_playing(clip: &mut ClipInstance, playing: bool) {
    // 0x1002a900 / 0x1002a960 visit every currently attached movie clip.
    clip.playing = playing;
    for obj in &mut clip.placed {
        if let PlacedKind::Clip(child) = &mut obj.kind {
            set_tree_playing(child, playing);
        }
    }
}

fn sync_children(clip: &mut ClipInstance, frame: u32, deep: bool) {
    for obj in &mut clip.placed {
        if let PlacedKind::Clip(child) = &mut obj.kind {
            let total = child.total_frames();
            if total > 0 && obj.placed_frame <= frame && (deep || aep_child(child)) {
                let offset = frame - obj.placed_frame;
                let target = if deep {
                    offset % total
                } else {
                    offset.min(total - 1)
                } + 1;
                child.playing = true;
                child.requested_frame = Some(target);
                child.deep_seek = deep && total > 1;
            }
        }
    }
}

fn instantiate(character: &Character) -> PlacedKind {
    match character {
        Character::Shape { shape_id, .. } => PlacedKind::Shape {
            shape_id: *shape_id,
        },
        Character::Sprite {
            frames,
            labels,
            tags,
            ..
        } => PlacedKind::Clip(Box::new(ClipInstance::new(
            frames.clone(),
            labels.clone(),
            tags.clone(),
            false,
        ))),
        Character::Dummy => PlacedKind::Dummy,
    }
}

/// Flattened leaf for the renderer: one shape instance in world space.
#[derive(Debug, Clone, PartialEq)]
pub struct DisplayLeaf {
    pub movie_name: Option<String>,
    pub object_id: u16,
    pub depth: u16,
    pub shape_id: u16,
    pub world: Matrix,
    pub mult_color: [f32; 4],
    pub add_color: [f32; 4],
    pub blend: u8,
    pub masks: Vec<[(f32, f32); 4]>,
}

/// Flatten a clip tree to leaf shapes with composed world matrices. The centre-pivot anchor is
/// folded in exactly once here: content is shifted so the character bbox centre sits at the
/// local origin before the placement matrix applies.
pub fn flatten(
    clip: &ClipInstance,
    registry: &BTreeMap<u16, Character>,
    parent: Matrix,
    out: &mut Vec<DisplayLeaf>,
    shape_bboxes: &dyn Fn(u16) -> Option<[f32; 4]>,
) {
    flatten_colored(
        clip,
        registry,
        parent,
        out,
        shape_bboxes,
        [1.0; 4],
        [0.0; 4],
        0,
        &[],
        None,
    );
}

#[allow(clippy::too_many_arguments)]
fn flatten_colored(
    clip: &ClipInstance,
    registry: &BTreeMap<u16, Character>,
    parent: Matrix,
    out: &mut Vec<DisplayLeaf>,
    shape_bboxes: &dyn Fn(u16) -> Option<[f32; 4]>,
    parent_mult: [f32; 4],
    parent_add: [f32; 4],
    parent_blend: u8,
    inherited_masks: &[[(f32, f32); 4]],
    parent_name: Option<&str>,
) {
    let mut masks = inherited_masks.to_vec();
    if let Some(rect) = clip.properties.rect_mask {
        masks.push(mask_points(parent, rect));
    }
    let mut ordered: Vec<&PlacedObject> = clip.placed.iter().collect();
    ordered.sort_by_key(|obj| obj.depth);
    for obj in ordered {
        if !obj.visible {
            continue;
        }
        let movie_name = obj.movie_name.as_deref().or(parent_name);
        let mult_color =
            std::array::from_fn(|channel| parent_mult[channel] * obj.mult_color[channel]);
        let add_color = std::array::from_fn(|channel| {
            parent_mult[channel] * obj.add_color[channel] + parent_add[channel]
        });
        // K112, libafp 0x100306f0: a non-normal parent overrides the child.
        let blend = if parent_blend != 0 || obj.blend <= 2 {
            parent_blend
        } else {
            obj.blend
        };
        let origin = obj
            .rotation_origin
            .as_deref()
            .and_then(|coords| coords.first_chunk::<2>())
            .copied();
        let matrix = clip.placement_matrix(obj);
        match &obj.kind {
            PlacedKind::Shape { shape_id } => {
                let Some(bbox) = shape_bboxes(*shape_id) else {
                    continue;
                };
                let anchor =
                    origin.unwrap_or([(bbox[0] + bbox[1]) / 2.0, (bbox[2] + bbox[3]) / 2.0]);
                let local = matrix.multiply(Matrix {
                    tx: -anchor[0],
                    ty: -anchor[1],
                    ..Matrix::IDENTITY
                });
                out.push(DisplayLeaf {
                    movie_name: movie_name.map(str::to_owned),
                    object_id: obj.object_id,
                    depth: obj.depth,
                    shape_id: *shape_id,
                    world: parent.multiply(local),
                    mult_color,
                    add_color,
                    blend,
                    masks: {
                        let mut masks = masks.clone();
                        if let Some(rect) = obj.properties.rect_mask {
                            masks.push(mask_points(parent.multiply(local), rect));
                        }
                        masks
                    },
                });
            }
            PlacedKind::Clip(child) => {
                // The placement translation targets the sprite's frame-0 content centre, so the
                // child content shifts by the sprite anchor before the placement matrix applies.
                let anchor = origin.unwrap_or_else(|| registry[&obj.character_id].anchor());
                let local = matrix.multiply(Matrix {
                    tx: -anchor[0],
                    ty: -anchor[1],
                    ..Matrix::IDENTITY
                });
                let world = parent.multiply(local);
                flatten_colored(
                    child,
                    registry,
                    world,
                    out,
                    shape_bboxes,
                    mult_color,
                    add_color,
                    blend,
                    &masks,
                    movie_name,
                );
            }
            PlacedKind::Dummy => {}
        }
    }
}

fn mask_points(world: Matrix, [left, right, top, bottom]: [f32; 4]) -> [(f32, f32); 4] {
    [(left, top), (right, top), (right, bottom), (left, bottom)].map(|(x, y)| world.apply(x, y))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn placed(index: u32, character: u16, name: &str) -> IrTag {
        serde_json::from_value(json!({
            "kind":"place_object","tag_id":127,"index":index,"object_id":index,"depth":index,
            "source_tag_id":character,"movie_name":name,"update":false,"projection":"none",
            "transform":{"a":1,"b":0,"c":0,"d":1,"tx":0,"ty":0,"tz":0},
            "mult_color":[1,1,1,1],"add_color":[0,0,0,0],"color_present":false,
            "has_color":false,"has_transform":false,"has_blend":false,
            "has_rotation_origin":false,"unhandled_flags":0
        }))
        .unwrap()
    }

    fn sprite(id: u16, tags: Vec<IrTag>, counts: &[u32]) -> IrTag {
        let mut start = 0;
        let frames = counts
            .iter()
            .map(|&count| {
                let row = FrameRow { start, count };
                start += count;
                row
            })
            .collect();
        IrTag::DefineSprite {
            tag_id: 121,
            index: u32::from(id) - 1,
            sprite_id: id,
            frames,
            labels: BTreeMap::new(),
            tags,
        }
    }

    #[test]
    fn child_clock_wraps_under_a_single_frame_parent() {
        let mut scene: Scene = serde_json::from_value(json!({
            "name":"demo","exported_name":"demo","fps":60,"rect":[0,8,0,8],
            "width":8,"height":8,"frames":[{"start":0,"count":3}],"tags":[]
        }))
        .unwrap();
        scene.tags = vec![
            sprite(1, Vec::new(), &[0, 0, 0]),
            sprite(2, vec![placed(0, 1, "lamp")], &[1]),
            placed(2, 2, "panel"),
        ];
        let mut instance = SceneInstance::new(&scene).unwrap();
        for expected in [1, 2, 3, 1, 2, 3, 1] {
            instance.step().unwrap();
            let panel = child_at_depth(&mut instance.root, 2).unwrap();
            assert_eq!(child_at_depth(panel, 0).unwrap().frame, expected);
        }
    }

    #[test]
    fn deep_stop_targets_only_the_attached_tree_unless_called_from_aep_dummy() {
        for (name, expected_root) in [("ordinary", true), ("aep_dummy", false)] {
            let mut scene: Scene = serde_json::from_value(json!({
                "name":"demo","exported_name":"demo","fps":60,"rect":[0,20,0,20],
                "width":20,"height":20,"frames":[{"start":0,"count":5},{"start":5,"count":0}],
                "tags":[]
            }))
            .unwrap();
            let stop = IrTag::DoAction {
                tag_id: 122,
                index: 1,
                bytecode_hex: "ff0043030c070000000113900e43012714320d00".into(),
                constants: Vec::new(),
            };
            scene.tags = vec![
                sprite(1, Vec::new(), &[]),
                sprite(2, vec![placed(0, 1, "leaf"), stop], &[1, 1]),
                sprite(3, Vec::new(), &[0, 0]),
                placed(3, 2, name),
                placed(4, 3, "sibling"),
            ];
            let mut instance = SceneInstance::new(&scene).unwrap();
            instance.step().unwrap();
            instance.step().unwrap();
            assert_eq!(instance.root.playing, expected_root);
            assert_eq!(
                child_at_depth(&mut instance.root, 4).unwrap().playing,
                expected_root
            );
            let child = child_at_depth(&mut instance.root, 3).unwrap();
            assert!(!child.playing);
            assert!(!child_at_depth(child, 0).unwrap().playing);
            apply_action(&mut instance.root, Action::DeepPlaying(true)).unwrap();
            let child = child_at_depth(&mut instance.root, 3).unwrap();
            assert!(child.playing);
            assert!(child_at_depth(child, 0).unwrap().playing);
        }
    }
}
