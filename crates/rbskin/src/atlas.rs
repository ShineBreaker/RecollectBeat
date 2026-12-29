use crate::catalog::{check_id, check_path, sheet_bounds, validate_sprite, Dict};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::io::Cursor;

const BORDER: u32 = 2;
const MAX_PIXELS: u64 = 16 * 1024 * 1024;
const MAX_SOURCE_PIXELS: u64 = 24 * 1024 * 1024;

pub struct CompiledAtlas {
    pub png: Vec<u8>,
    pub manifest: String,
}

#[derive(Deserialize)]
struct Plan {
    sprites: Dict,
    #[serde(default)]
    components: Dict,
}

struct Image {
    pixels: Vec<u8>,
    w: u32,
    channels: usize,
}
#[derive(Clone, Copy, Eq, Ord, PartialEq, PartialOrd)]
struct Rect {
    x: u32,
    y: u32,
    w: u32,
    h: u32,
}
struct Piece {
    names: Vec<String>,
    source: Rect,
    image: usize,
    extent: [u32; 2],
}

// Only backdrop art may be reduced: digits, guides and frame grids keep their exact pixels.
// Halve the largest candidate first; common one-page selections never take this path.
fn fit(pieces: &mut [Piece], limit: u32) -> Result<(Vec<Rect>, u32, u32), String> {
    loop {
        pieces.sort_by_key(|p| {
            (
                std::cmp::Reverse(p.extent[1]),
                std::cmp::Reverse(p.extent[0]),
            )
        });
        if let Some(result) = (64..limit)
            .step_by(128)
            .chain([limit])
            .filter_map(|width| place(pieces, width, limit))
            .min_by_key(|(_, w, h)| w * h)
        {
            return Ok(result);
        }
        let Some(piece) = pieces
            .iter_mut()
            .filter(|p| {
                p.names.iter().all(|n| {
                    matches!(
                        n.as_str(),
                        "bg_playfield" | "bg_playfield_clear" | "bg_clear_eff"
                    )
                }) && p.extent.into_iter().max().is_some_and(|v| v > 256)
            })
            .max_by_key(|p| p.extent[0] * p.extent[1])
        else {
            return Err(format!(
                "active atlas exceeds {limit}px or 16 MP; select smaller resources"
            ));
        };
        piece.extent = piece.extent.map(|s| s.div_ceil(2));
    }
}

fn sample(image: &Image, x: u32, y: u32) -> [u8; 4] {
    let i = (y * image.w + x) as usize * image.channels;
    if image.channels == 4 {
        [
            image.pixels[i],
            image.pixels[i + 1],
            image.pixels[i + 2],
            image.pixels[i + 3],
        ]
    } else {
        let gray = image.pixels[i];
        [gray, gray, gray, image.pixels[i + 1]]
    }
}

fn filtered(image: &Image, src: Rect, dst: Rect, x: u32, y: u32) -> [u8; 4] {
    if src.w == dst.w && src.h == dst.h {
        return sample(image, src.x + x, src.y + y);
    }
    let span = |n: u32, input: u32, output: u32| {
        let start = |i: u32| (u64::from(i) * u64::from(input) / u64::from(output)) as u32;
        start(n)..start(n + 1)
    };
    let mut sum = [0_u64; 4];
    let mut count = 0;
    for sy in span(y, src.h, dst.h) {
        for sx in span(x, src.w, dst.w) {
            let pixel = sample(image, src.x + sx, src.y + sy);
            let alpha = u64::from(pixel[3]);
            for c in 0..3 {
                sum[c] += u64::from(pixel[c]) * alpha;
            }
            sum[3] += alpha;
            count += 1;
        }
    }
    let mut out = [0; 4];
    if let Some(alpha) = std::num::NonZeroU64::new(sum[3]) {
        for c in 0..3 {
            out[c] = ((sum[c] + sum[3] / 2) / alpha) as u8;
        }
        out[3] = ((sum[3] + count / 2) / count) as u8;
    }
    out
}

fn decode(bytes: &[u8]) -> Result<Image, String> {
    let mut decoder = png::Decoder::new(Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::ALPHA | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().map_err(|e| e.to_string())?;
    let (w, h) = reader.info().size();
    if u64::from(w) * u64::from(h) > MAX_SOURCE_PIXELS {
        return Err("source image too large".into());
    }
    let size = reader
        .output_buffer_size()
        .ok_or("invalid PNG output size")?;
    let mut pixels = vec![0; size];
    let info = reader.next_frame(&mut pixels).map_err(|e| e.to_string())?;
    if info.width != w || info.height != h {
        return Err("partial PNG frame not supported".into());
    }
    let channels = match info.color_type {
        png::ColorType::Rgba => 4,
        png::ColorType::GrayscaleAlpha => 2,
        _ => return Err("unexpected PNG format".into()),
    };
    if size != w as usize * h as usize * channels {
        return Err("unexpected PNG size".into());
    }
    Ok(Image {
        w,
        pixels,
        channels,
    })
}

fn encode(pixels: &[u8], w: u32, h: u32) -> Result<Vec<u8>, String> {
    let mut png = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut png, w, h);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_compression(png::Compression::Fast);
        let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
        writer.write_image_data(pixels).map_err(|e| e.to_string())?;
        writer.finish().map_err(|e| e.to_string())?;
    }
    Ok(png)
}

fn read_rect(sprite: &Value, [width, height]: [u32; 2]) -> Result<Rect, String> {
    validate_sprite(sprite)?;
    if let Some(size) = sprite.get("source_size") {
        if *size != json!([width, height]) {
            return Err("atlas size mismatch".into());
        }
    }
    let [x, y, w, h] = match sprite.get("rect") {
        Some(v) => serde_json::from_value(v.clone()).map_err(|_| "invalid crop")?,
        None => [0, 0, width, height],
    };
    if x.checked_add(w).is_none_or(|r| r > width) || y.checked_add(h).is_none_or(|b| b > height) {
        return Err("source crop exceeds image".into());
    }
    if sprite.get("grid").is_some() {
        let [cols, rows] = sheet_bounds(sprite)?;
        if w < cols || h < rows {
            return Err("empty animation cell".into());
        }
    }
    Ok(Rect { x, y, w, h })
}

fn place(pieces: &[Piece], width: u32, limit: u32) -> Option<(Vec<Rect>, u32, u32)> {
    let (mut x, mut y, mut bottom, mut right) = (0, 0, 1, 1);
    let mut result = Vec::with_capacity(pieces.len());
    for piece in pieces {
        let [w, h] = piece.extent;
        let dx = w + 2 * BORDER;
        let dy = h + 2 * BORDER;
        if dx > width {
            return None;
        }
        if x + dx > width {
            x = 0;
            y = bottom;
        }
        if y + dy > limit {
            return None;
        }
        result.push(Rect {
            x: x + BORDER,
            y: y + BORDER,
            w,
            h,
        });
        bottom = bottom.max(y + dy);
        x += dx;
        right = right.max(x);
    }
    if u64::from(right) * u64::from(bottom) > MAX_PIXELS {
        return None;
    }
    Some((result, right, bottom))
}

fn blit(image: &Image, src: Rect, pixels: &mut [u8], stride: u32, dst: Rect) {
    for dy in 0..dst.h + 2 * BORDER {
        let sy = dy.saturating_sub(BORDER).min(dst.h - 1);
        for dx in 0..dst.w + 2 * BORDER {
            let sx = dx.saturating_sub(BORDER).min(dst.w - 1);
            let j = ((dst.y - BORDER + dy) * stride + dst.x - BORDER + dx) as usize * 4;
            pixels[j..j + 4].copy_from_slice(&filtered(image, src, dst, sx, sy));
        }
    }
}

/// Compile selected resources only. Source bytes are requested once per (pack, path); decoded
/// pixels live for one source at a time, even when many roles reference the same legacy atlas.
pub fn compile_atlas(
    resolved_json: &str,
    max_edge: u32,
    mut read: impl FnMut(&str, &str) -> Result<Vec<u8>, String>,
) -> Result<CompiledAtlas, String> {
    let Plan {
        sprites,
        components,
    } = serde_json::from_str(resolved_json).map_err(|e| e.to_string())?;
    if sprites.len() > 8192 || max_edge == 0 {
        return Err("invalid atlas limits".into());
    }
    let limit = max_edge.min(8192);
    let mut groups: BTreeMap<(&str, &str), Vec<(&String, &Value)>> = BTreeMap::new();
    for (name, sprite) in &sprites {
        check_id(name)?;
        let pack = sprite["pack"].as_str().ok_or("missing pack")?;
        let path = sprite["src"].as_str().ok_or("missing src")?;
        check_id(pack)?;
        check_path(path)?;
        groups.entry((pack, path)).or_default().push((name, sprite));
    }
    let mut pieces = Vec::new();
    let mut sources = Vec::new();
    let mut budget = 128 * 1024 * 1024usize;
    for ((pack, path), items) in groups {
        let bytes = read(pack, path).map_err(|e| format!("{pack}/{path}: {e}"))?;
        budget = budget
            .checked_sub(bytes.len())
            .ok_or("compressed source budget exceeded")?;
        let reader = png::Decoder::new(Cursor::new(&bytes))
            .read_info()
            .map_err(|e| format!("{pack}/{path}: {e}"))?;
        let (w, h) = reader.info().size();
        if u64::from(w) * u64::from(h) > MAX_SOURCE_PIXELS {
            return Err("source image too large".into());
        }
        // A single sheet can supply several effects, each with a different frame interval.
        let mut unique = BTreeMap::new();
        for (name, v) in items {
            let source = read_rect(v, [w, h]).map_err(|e| format!("{name}: {e}"))?;
            unique
                .entry(source)
                .or_insert_with(Vec::new)
                .push(name.clone());
        }
        for (source, names) in unique {
            pieces.push(Piece {
                names,
                source,
                extent: [source.w, source.h],
                image: sources.len(),
            });
        }
        sources.push(bytes);
    }
    let (positions, w, h) = fit(&mut pieces, limit)?;
    let mut warnings = Vec::new();
    let mut pixels = vec![0; (w * h * 4) as usize];
    let mut rects = Dict::new();
    let mut roles = Dict::new();
    let mut metrics = Dict::new();
    let mut copies: Vec<Vec<_>> = (0..sources.len()).map(|_| Vec::new()).collect();
    for (piece, dst) in pieces.into_iter().zip(positions) {
        copies[piece.image].push((piece.source, dst));
        for name in piece.names {
            rects.insert(
                name.clone(),
                json!({"x":dst.x,"y":dst.y,"w":dst.w,"h":dst.h}),
            );
            roles.insert(name.clone(), json!(name));
            let mut metric = Dict::new();
            for key in [
                "logical_size",
                "dpi_scale",
                "anchor",
                "blend",
                "filter",
                "offset",
                "proj_mode",
            ] {
                if let Some(v) = sprites[&name].get(key) {
                    metric.insert(key.into(), v.clone());
                }
            }
            if (dst.w, dst.h) != (piece.source.w, piece.source.h) {
                let dpi = metric
                    .get("dpi_scale")
                    .and_then(Value::as_f64)
                    .unwrap_or(1.0);
                metric.entry("logical_size").or_insert_with(|| {
                    json!([
                        f64::from(piece.source.w) / dpi,
                        f64::from(piece.source.h) / dpi
                    ])
                });
                warnings.push(format!(
                    "{name}: downsampled {}x{} to {}x{}",
                    piece.source.w, piece.source.h, dst.w, dst.h
                ));
            }
            if !metric.is_empty() {
                metrics.insert(name, Value::Object(metric));
            }
        }
    }
    for (bytes, regions) in sources.into_iter().zip(copies) {
        let image = decode(&bytes)?;
        for (src, dst) in regions {
            blit(&image, src, &mut pixels, w, dst);
        }
    }
    let manifest = json!({
        "atlas": {"width":w, "height":h}, "sprites":rects, "roles":roles,
        "metrics":metrics, "components":components, "warnings":warnings
    })
    .to_string();
    Ok(CompiledAtlas {
        png: encode(&pixels, w, h)?,
        manifest,
    })
}
