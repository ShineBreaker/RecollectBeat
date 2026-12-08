//! Skin decode, portable so host tests can exercise the PNG path.
//!
//! The atlas is drawn by this project and lives in the repository at `assets/skin/`
//! (`pack.py` rasterizes the hand-drawn SVGs); the APK ships it as an asset. The renderer
//! consumes straight-alpha RGBA8 plus the manifest JSON, exactly what `pack.py` writes.

/// Decoded atlas pixels; the manifest JSON passes through unchecked because the renderer
/// validates it (and reports sprite/role counts).
pub struct DecodedSkin {
    pub pixels: Vec<u8>,
    pub width: u32,
    pub height: u32,
    pub manifest_json: String,
}

/// Decodes a PNG into RGBA8. The atlas must already be 8-bit RGBA; anything else is rejected
/// rather than silently converted, because `pack.py` output is deterministic RGBA and a
/// mismatch means the wrong file was bundled.
pub fn decode_png_rgba(bytes: &[u8], manifest_json: String) -> Result<DecodedSkin, String> {
    let (info, pixels) = read_png(bytes, png::Transformations::IDENTITY)?;
    if info.color_type != png::ColorType::Rgba || info.bit_depth != png::BitDepth::Eight {
        return Err(format!(
            "png is {:?}/{:?}, expected RGBA8",
            info.color_type, info.bit_depth
        ));
    }
    Ok(DecodedSkin {
        pixels,
        width: info.width,
        height: info.height,
        manifest_json,
    })
}

fn read_png(
    bytes: &[u8],
    transformations: png::Transformations,
) -> Result<(png::OutputInfo, Vec<u8>), String> {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_transformations(transformations);
    let mut reader = decoder
        .read_info()
        .map_err(|e| format!("png header: {e}"))?;
    let size = reader
        .output_buffer_size()
        .ok_or_else(|| "png: unknown output size".to_owned())?;
    let mut pixels = vec![0u8; size];
    let info = reader
        .next_frame(&mut pixels)
        .map_err(|e| format!("png decode: {e}"))?;
    pixels.truncate(info.buffer_size());
    Ok((info, pixels))
}

#[cfg(any(test, target_os = "android"))]
fn animation_png(bytes: &[u8]) -> Result<rbrender::animation::AnimationImage, String> {
    // Keep straight alpha for the AFP blend pipeline, including indexed PNG tRNS.
    let (info, pixels) = read_png(
        bytes,
        png::Transformations::ALPHA | png::Transformations::STRIP_16,
    )?;
    let pixels = match info.color_type {
        png::ColorType::Rgba => pixels,
        png::ColorType::GrayscaleAlpha => pixels
            .as_chunks::<2>()
            .0
            .iter()
            .flat_map(|&[gray, alpha]| [gray, gray, gray, alpha])
            .collect(),
        color => return Err(format!("png: unexpected expanded color type {color:?}")),
    };
    Ok(rbrender::animation::AnimationImage {
        pixels,
        width: info.width,
        height: info.height,
    })
}

#[cfg(any(test, target_os = "android"))]
pub struct LoadedAnimations {
    pub assets: rbrender::animation::AnimationAssets,
    pub touch: rbrender::animation::CardTouch,
    pub pitch: [f32; 2],
    pub result_layouts: std::collections::BTreeMap<&'static str, rbrender::animation::ScorePanel>,
}

#[cfg(any(test, target_os = "android"))]
pub fn load_animations(directory: &std::path::Path) -> Result<LoadedAnimations, String> {
    use rbrender::animation::{compile_archive, AnimationAsset, AnimationAssets, BINDINGS};
    let mut assets = AnimationAssets::new();
    let mut touch = None;
    let mut pitch = None;
    let mut result_layouts = std::collections::BTreeMap::new();
    let archives: std::collections::BTreeSet<_> =
        BINDINGS.iter().map(|(_, archive, _)| archive).collect();
    for &archive in archives {
        let path = directory.join(format!("{archive}.anim.json"));
        let json = match std::fs::read_to_string(&path) {
            Ok(json) => json,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => return Err(format!("{}: {error}", path.display())),
        };
        let textures = directory.join("textures").join(archive);
        let mut cache = std::collections::BTreeMap::new();
        let compiled = compile_archive(&json, archive)?;
        touch = touch.or(compiled.card_touch);
        pitch = pitch.or(compiled.card_pitch);
        result_layouts.extend(compiled.result_layouts);
        if compiled.hud_swing.is_some() {
            assets.hud_swing = compiled.hud_swing;
        }
        if compiled.hard_hud_swing.is_some() {
            assets.hard_hud_swing = compiled.hard_hud_swing;
            assets.hard_bar_swing = compiled.hard_bar_swing;
        }
        for (role, animation) in compiled.clips {
            let images = animation
                .textures
                .iter()
                .enumerate()
                .map(|(index, name)| {
                    if let Some(image) = cache.get(name) {
                        return Ok(std::sync::Arc::clone(image));
                    }
                    let path = textures.join(format!("{name}.png"));
                    let bytes = match std::fs::read(&path) {
                        Ok(bytes) => bytes,
                        Err(error) => {
                            if error.kind() == std::io::ErrorKind::NotFound {
                                if let Some(blank) = animation.missing_variant(index) {
                                    return Ok(blank);
                                }
                            }
                            return Err(format!("{}: {error}", path.display()));
                        }
                    };
                    let image = animation_png(&bytes)
                        .map_err(|error| format!("{}: {error}", path.display()))?;
                    let result = std::sync::Arc::new(image);
                    cache.insert(name.clone(), std::sync::Arc::clone(&result));
                    Ok::<_, String>(result)
                })
                .collect::<Result<Vec<_>, _>>()?;
            assets.insert(role, AnimationAsset { animation, images });
        }
    }
    Ok(LoadedAnimations {
        assets,
        touch: touch.unwrap_or_else(rbrender::animation::builtin_card_touch),
        pitch: pitch.unwrap_or(rbrender::animation::CARD_PITCH),
        result_layouts,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn animation_png_preserves_palette_and_grayscale_alpha() {
        let mut indexed = Vec::new();
        {
            let mut encoder = png::Encoder::new(&mut indexed, 2, 1);
            encoder.set_color(png::ColorType::Indexed);
            encoder.set_depth(png::BitDepth::One);
            encoder.set_palette(&[11, 120, 209, 98, 42, 18]);
            encoder.set_trns(&[96]);
            encoder
                .write_header()
                .unwrap()
                .write_image_data(&[0x40])
                .unwrap();
        }
        assert_eq!(
            animation_png(&indexed).unwrap().pixels,
            [11, 120, 209, 96, 98, 42, 18, 255]
        );
        let mut grayscale = Vec::new();
        {
            let mut encoder = png::Encoder::new(&mut grayscale, 1, 1);
            encoder.set_color(png::ColorType::GrayscaleAlpha);
            encoder.set_depth(png::BitDepth::Sixteen);
            encoder
                .write_header()
                .unwrap()
                .write_image_data(&[85, 85, 32, 32])
                .unwrap();
        }
        assert_eq!(animation_png(&grayscale).unwrap().pixels, [85, 85, 85, 32]);
    }

    #[test]
    fn reads_exported_background_and_textures() {
        let Some(dir) = std::env::var_os("RB_ANIM_DIR") else {
            return;
        };
        let loaded = load_animations(std::path::Path::new(&dir)).unwrap();
        assert!(!loaded.touch.is_empty());
        assert!(loaded.pitch[0] > 0.);
        assert!(loaded
            .assets
            .hud_swing
            .as_ref()
            .is_some_and(|s| s.len() == 36));
        // The HARD layout ships its own entrance and versus-bar samples (K211).
        let hard = loaded
            .assets
            .hard_hud_swing
            .as_ref()
            .expect("gmbase_01 body swing");
        let bar = loaded
            .assets
            .hard_bar_swing
            .as_ref()
            .expect("gmbase_01 bar swing");
        assert_eq!((hard.len(), bar.len()), (36, 36));
        assert_eq!((hard.at(5), bar.at(5)), (373.65, 374.0));
        for panel in loaded.result_layouts.values() {
            assert!(panel.period >= panel.frames.len());
        }
        let assets = loaded.assets;
        for (role, frames) in [
            (rbrender::animation::Role::LifeGaugeYou, 241),
            (rbrender::animation::Role::LifeGaugeRival, 241),
            (rbrender::animation::Role::Danger, 60),
            (rbrender::animation::Role::DangerEff, 60),
        ] {
            let asset = assets.get(&role).unwrap_or_else(|| panic!("{role:?}"));
            assert_eq!(asset.animation.frame_count(), frames, "{role:?}");
        }
        let asset = &assets[&rbrender::animation::Role::Background];
        assert_eq!(asset.images.len(), 2);
        assert_eq!(asset.animation.textures.len(), asset.images.len());
        assert!(asset
            .images
            .iter()
            .all(|image| image.pixels.iter().any(|byte| *byte != 0)));
    }

    /// Encodes a solid-color RGBA PNG with the `png` crate and round-trips the decoder.
    #[test]
    fn round_trips_rgba8() {
        let mut encoded = Vec::new();
        {
            let mut encoder = png::Encoder::new(&mut encoded, 4, 2);
            encoder.set_color(png::ColorType::Rgba);
            encoder.set_depth(png::BitDepth::Eight);
            let mut writer = encoder.write_header().expect("header");
            writer
                .write_image_data(&[255u8, 0, 0, 255].repeat(8))
                .expect("pixels");
        }
        let skin = decode_png_rgba(&encoded, "{}".to_owned()).expect("decode");
        assert_eq!((skin.width, skin.height), (4, 2));
        assert_eq!(skin.pixels.len(), 4 * 2 * 4);
        assert_eq!(&skin.pixels[..4], &[255, 0, 0, 255]);
    }

    #[test]
    fn rejects_rgb() {
        let mut encoded = Vec::new();
        {
            let mut encoder = png::Encoder::new(&mut encoded, 2, 2);
            encoder.set_color(png::ColorType::Rgb);
            encoder.set_depth(png::BitDepth::Eight);
            let mut writer = encoder.write_header().expect("header");
            writer
                .write_image_data(&[0u8, 0, 0].repeat(4))
                .expect("pixels");
        }
        let error = match decode_png_rgba(&encoded, "{}".to_owned()) {
            Ok(_) => panic!("rgb input must be rejected"),
            Err(error) => error,
        };
        assert!(error.contains("expected RGBA8"), "{error}");
    }

    #[test]
    fn rejects_garbage() {
        assert!(decode_png_rgba(b"not a png", "{}".to_owned()).is_err());
    }
}
