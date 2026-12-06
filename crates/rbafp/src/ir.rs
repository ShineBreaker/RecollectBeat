//! IR schema (serde). Mirrors `viewer/scripts/export_anim.py` output and doubles as the open
//! authoring format; unknown fields are rejected (contract F12).

use serde::Deserialize;
use std::collections::BTreeMap;

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AnimPackage {
    pub ir_version: u32,
    pub archive: String,
    pub source_sha256: Option<String>,
    pub scenes: Vec<Scene>,
    #[serde(default)]
    pub warnings: Vec<String>,
}

impl AnimPackage {
    pub fn parse(json: &str) -> Result<Self, serde_json::Error> {
        let package: Self = serde_json::from_str(json)?;
        if package.ir_version != 1 {
            return Err(serde::de::Error::custom(format!(
                "unknown animation IR version {}",
                package.ir_version
            )));
        }
        Ok(package)
    }

    pub fn scene(&self, name: &str) -> Option<&Scene> {
        self.scenes
            .iter()
            .find(|s| s.name == name || s.exported_name == name)
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Scene {
    pub name: String,
    pub exported_name: String,
    pub fps: f32,
    pub rect: [i32; 4],
    pub width: i32,
    pub height: i32,
    pub background_color: Option<[u8; 4]>,
    #[serde(default)]
    pub labels: BTreeMap<String, u16>,
    pub frames: Vec<FrameRow>,
    pub tags: Vec<IrTag>,
    #[serde(default)]
    pub shapes: BTreeMap<String, GeoShape>,
    #[serde(default)]
    pub unhandled: Vec<serde_json::Value>,
    #[serde(default)]
    pub imported_tags: BTreeMap<String, Vec<String>>,
    #[serde(default)]
    pub exported_tags: BTreeMap<String, u16>,
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FrameRow {
    pub start: u32,
    pub count: u32,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum IrTag {
    Shape {
        tag_id: u16,
        index: u32,
        shape_id: u16,
        reference: String,
    },
    DefineSprite {
        tag_id: u16,
        index: u32,
        sprite_id: u16,
        frames: Vec<FrameRow>,
        #[serde(default)]
        labels: BTreeMap<String, u16>,
        tags: Vec<IrTag>,
    },
    PlaceObject(Box<PlaceObject>),
    PlaceCamera {
        tag_id: u16,
        index: u32,
        depth: u16,
        position: Option<[f32; 3]>,
        focal_length: Option<f32>,
    },
    RemoveObject {
        tag_id: u16,
        index: u32,
        object_id: u16,
        depth: u16,
    },
    DoAction {
        tag_id: u16,
        index: u32,
        bytecode_hex: String,
        #[serde(default)]
        constants: Vec<String>,
    },
    #[serde(other)]
    Unknown,
}

impl IrTag {
    pub fn index(&self) -> u32 {
        match self {
            IrTag::Shape { index, .. }
            | IrTag::DefineSprite { index, .. }
            | IrTag::PlaceCamera { index, .. }
            | IrTag::RemoveObject { index, .. }
            | IrTag::DoAction { index, .. } => *index,
            IrTag::PlaceObject(p) => p.index,
            IrTag::Unknown => u32::MAX,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlaceObject {
    pub tag_id: u16,
    pub index: u32,
    pub object_id: u16,
    pub depth: u16,
    pub update: bool,
    pub source_tag_id: Option<u16>,
    pub label_name: Option<u16>,
    pub movie_name: Option<String>,
    pub blend: Option<u8>,
    pub transform: TransformRow,
    pub basis3d: Option<[f32; 9]>,
    #[serde(default)]
    pub matrix_parts: MatrixParts,
    #[serde(default)]
    pub color_parts: ColorParts,
    pub rotation_origin: Option<Vec<f32>>,
    pub projection: String,
    pub mult_color: [f32; 4],
    pub add_color: [f32; 4],
    pub color_present: bool,
    pub has_transform: bool,
    pub has_color: bool,
    pub has_blend: bool,
    pub has_rotation_origin: bool,
    pub unhandled_flags: u64,
    #[serde(default)]
    pub triggers: Vec<TriggerRow>,
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TransformRow {
    pub a: f32,
    pub b: f32,
    pub c: f32,
    pub d: f32,
    pub tx: f32,
    pub ty: f32,
    pub tz: f32,
}

#[derive(Debug, Clone, Copy, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MatrixParts {
    #[serde(default)]
    pub scale: bool,
    #[serde(default)]
    pub rotate: bool,
    #[serde(default)]
    pub translate: bool,
    #[serde(default)]
    pub scale_fine: bool,
    #[serde(default)]
    pub rotate_fine: bool,
    #[serde(default)]
    pub matrix3d: bool,
}

#[derive(Debug, Clone, Copy, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ColorParts {
    #[serde(default)]
    pub mult: bool,
    #[serde(default)]
    pub add: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TriggerRow {
    pub event_flags: u32,
    pub event_size: u32,
    pub bytecode_hex: String,
    #[serde(default)]
    pub constants: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GeoShape {
    #[serde(default)]
    pub file_flags: u32,
    #[serde(default)]
    pub bounds: Option<[f32; 4]>,
    #[serde(default)]
    pub vertex_points: Vec<[f32; 2]>,
    #[serde(default)]
    pub tex_points: Vec<[f32; 2]>,
    #[serde(default)]
    pub labels: Vec<String>,
    #[serde(default)]
    pub render_params: Vec<GeoRenderParam>,
    #[serde(default)]
    pub missing: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GeoRenderParam {
    pub mode: u8,
    pub flags: u8,
    pub tex_index: u16,
    pub tex2_index: u16,
    pub tri_count: u16,
    #[serde(default)]
    pub indices: Vec<u16>,
    #[serde(default)]
    pub local_uv: Vec<[f32; 2]>,
    pub rgba: String,
    pub texture: Option<String>,
    pub blend_color: Option<Vec<f32>>,
}
