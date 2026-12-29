//! Skin decode, portable so host tests can exercise the PNG path.
//!
//! The atlas is drawn by this project and lives in the repository at `assets/skin/`
//! (`pack.py` rasterizes the hand-drawn SVGs); the APK ships it as an asset. The renderer
//! consumes straight-alpha RGBA8 plus the manifest JSON, exactly what `pack.py` writes.

#[cfg(any(test, target_os = "android"))]
pub(crate) mod hud;

/// Decoded atlas pixels; the manifest JSON passes through unchecked because the renderer
/// validates it (and reports sprite/role counts).
pub struct DecodedSkin {
    pub pixels: Vec<u8>,
    pub width: u32,
    pub height: u32,
    pub manifest_json: String,
}

/// Compressed skin source kept across presenter rebuilds. Pixels are decoded only while
/// uploading to a presenter and dropped immediately afterwards.
pub struct SkinSource {
    pub png: Vec<u8>,
    pub manifest_json: String,
    pub width: u32,
    pub height: u32,
}

/// Only invoked for a new staging directory. The host publishes the directory after both files
/// and the selected audio, chrome and movies have been installed successfully.
pub fn compile_into(
    resolved: &str,
    root: &std::path::Path,
    dest: &std::path::Path,
) -> Result<(), String> {
    use std::fs;
    let root = root.canonicalize().map_err(|e| e.to_string())?;
    let atlas = rbskin::compile_atlas(resolved, 4096, |pack, path| {
        let pack_dir = root.join(pack);
        let file = pack_dir
            .join(path)
            .canonicalize()
            .map_err(|e| e.to_string())?;
        if !file.starts_with(&pack_dir)
            || !file.is_file()
            || file.metadata().map_err(|e| e.to_string())?.len() > 64 * 1024 * 1024
        {
            return Err("invalid skin file or size".into());
        }
        fs::read(file).map_err(|e| e.to_string())
    })?;
    fs::create_dir_all(dest).map_err(|e| e.to_string())?;
    fs::write(dest.join("atlas.png"), atlas.png).map_err(|e| e.to_string())?;
    fs::write(dest.join("atlas.json"), atlas.manifest).map_err(|e| e.to_string())
}

pub fn decode_skin(source: &SkinSource) -> Result<DecodedSkin, String> {
    decode_png_rgba(&source.png, &source.manifest_json)
}

/// Decodes any valid PNG (RGBA8, RGB8, indexed palette + tRNS, grayscale, grayscale-alpha, or
/// 16-bit) into straight-alpha RGBA8 so imported skin atlases are not rejected unnecessarily.
pub fn decode_png_rgba(bytes: &[u8], manifest_json: &str) -> Result<DecodedSkin, String> {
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
    Ok(DecodedSkin {
        pixels,
        width: info.width,
        height: info.height,
        manifest_json: manifest_json.to_owned(),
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
pub enum AnimationImageSource {
    Png {
        name: String,
        bytes: std::sync::Arc<[u8]>,
    },
    Missing,
}

#[cfg(any(test, target_os = "android"))]
pub struct AnimationClipSource {
    pub role: rbrender::animation::Role,
    pub texture_dir: String,
    pub animation: rbrender::animation::Animation,
    pub images: Vec<AnimationImageSource>,
}

#[cfg(any(test, target_os = "android"))]
pub struct AnimationArchiveSource {
    pub archive: String,
    pub clips: Vec<AnimationClipSource>,
}

/// Animation geometry plus compressed PNGs. Decoded pixels are never kept across uploads:
/// each archive is decoded just before its GPU upload and released afterwards.
#[cfg(any(test, target_os = "android"))]
pub struct AnimationSource {
    archives: Vec<AnimationArchiveSource>,
    pub hud_swing: Option<rbrender::animation::HudSwing>,
    pub hard_hud_swing: Option<rbrender::animation::HudSwing>,
    pub hard_bar_swing: Option<rbrender::animation::HudSwing>,
}

#[cfg(any(test, target_os = "android"))]
impl AnimationSource {
    pub fn archives(&self) -> &[AnimationArchiveSource] {
        &self.archives
    }

    pub fn archive(&self, name: &str) -> Option<&AnimationArchiveSource> {
        self.archives.iter().find(|archive| archive.archive == name)
    }

    pub fn role_count(&self) -> usize {
        self.archives
            .iter()
            .map(|archive| archive.clips.len())
            .sum()
    }

    pub fn contains(&self, role: rbrender::animation::Role) -> bool {
        self.archives
            .iter()
            .any(|archive| archive.clips.iter().any(|clip| clip.role == role))
    }

    pub fn ready_frames(&self) -> Option<usize> {
        self.archives
            .iter()
            .flat_map(|archive| &archive.clips)
            .find(|clip| clip.role == rbrender::animation::Role::Ready)
            .map(|clip| clip.animation.frame_count())
    }
}

#[cfg(any(test, target_os = "android"))]
pub struct LoadedAnimations {
    pub source: AnimationSource,
    pub touch: rbrender::animation::CardTouch,
    pub pitch: [f32; 2],
    pub result_layouts: std::collections::BTreeMap<&'static str, rbrender::animation::ScorePanel>,
    pub warnings: Vec<String>,
}

#[cfg(any(test, target_os = "android"))]
pub fn decode_archive_assets(
    archive: &AnimationArchiveSource,
    include: &impl Fn(rbrender::animation::Role) -> bool,
) -> Result<rbrender::animation::AnimationAssets, String> {
    use rbrender::animation::{AnimationAsset, AnimationAssets, AnimationImage};
    use std::collections::HashMap;
    use std::sync::Arc;

    let mut assets = AnimationAssets::new();
    let mut decoded: HashMap<String, Arc<AnimationImage>> = HashMap::new();
    for clip in &archive.clips {
        if !include(clip.role) {
            continue;
        }
        let images = clip
            .images
            .iter()
            .enumerate()
            .map(|(index, source)| match source {
                AnimationImageSource::Missing => {
                    clip.animation.missing_variant(index).ok_or_else(|| {
                        format!("{}: required texture {} is missing", archive.archive, index)
                    })
                }
                AnimationImageSource::Png { name, bytes } => {
                    if let Some(image) = decoded.get(name) {
                        return Ok(Arc::clone(image));
                    }
                    let image = Arc::new(
                        animation_png(bytes)
                            .map_err(|error| format!("{}: {name}: {error}", archive.archive))?,
                    );
                    decoded.insert(name.to_owned(), Arc::clone(&image));
                    Ok(image)
                }
            })
            .collect::<Result<Vec<_>, String>>()?;
        assets.insert(
            clip.role,
            AnimationAsset {
                animation: clip.animation.clone(),
                images,
            },
        );
    }
    Ok(assets)
}

#[cfg(any(test, target_os = "android"))]
mod selection;

#[cfg(any(test, target_os = "android"))]
pub fn load_animations(directory: &std::path::Path) -> Result<LoadedAnimations, String> {
    let mut sources = Vec::new();
    let mut touch = None;
    let mut pitch = None;
    let mut result_layouts = std::collections::BTreeMap::new();
    let mut hud_swing = None;
    let mut hard_hud_swing = None;
    let mut hard_bar_swing = None;
    let mut warnings = Vec::new();
    for selection in selection::selected(directory)? {
        let archive = selection.archive.as_str();
        let folder = directory.join(&selection.pack);
        let path = folder.join(format!("{archive}.anim.json"));
        let json = match std::fs::read_to_string(&path) {
            Ok(json) => json,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => {
                let message = format!("{}: {error}", path.display());
                log::warn!("skipping unreadable animation archive: {message}");
                warnings.push(message);
                continue;
            }
        };
        let compiled = match selection.compile(&json) {
            Ok(compiled) => compiled,
            Err(error) => {
                let message = format!("{archive}: {error}");
                log::warn!("skipping invalid animation archive: {message}");
                warnings.push(message);
                continue;
            }
        };
        let textures = folder.join("textures").join(archive);
        let mut cache = std::collections::BTreeMap::<String, std::sync::Arc<[u8]>>::new();
        let mut clips = Vec::new();
        for (role, animation) in compiled.clips {
            let images = animation
                .textures
                .iter()
                .enumerate()
                .map(|(index, name)| {
                    if let Some(bytes) = cache.get(name) {
                        return Ok(AnimationImageSource::Png {
                            name: name.to_owned(),
                            bytes: std::sync::Arc::clone(bytes),
                        });
                    }
                    if name.contains(['/', '\\']) {
                        return Err("invalid texture name".to_owned());
                    }
                    rbskin::check_path(name)?;
                    let path = textures.join(format!("{name}.png"));
                    let bytes = match std::fs::read(&path) {
                        Ok(bytes) => bytes,
                        Err(error) => {
                            if error.kind() == std::io::ErrorKind::NotFound
                                && animation.missing_variant(index).is_some()
                            {
                                return Ok(AnimationImageSource::Missing);
                            }
                            return Err(format!("{}: {error}", path.display()));
                        }
                    };
                    let bytes: std::sync::Arc<[u8]> = bytes.into();
                    cache.insert(name.to_owned(), std::sync::Arc::clone(&bytes));
                    Ok(AnimationImageSource::Png {
                        name: name.to_owned(),
                        bytes,
                    })
                })
                .collect::<Result<Vec<_>, _>>();
            match images {
                Ok(images) => clips.push(AnimationClipSource {
                    role,
                    texture_dir: selection.textures(),
                    animation,
                    images,
                }),
                Err(error) => {
                    let message = format!("{archive}/{role:?}: {error}");
                    log::warn!("skipping animation clip with missing texture: {message}");
                    warnings.push(message);
                }
            }
        }
        touch = touch.or(compiled.card_touch);
        pitch = pitch.or(compiled.card_pitch);
        result_layouts.extend(compiled.result_layouts);
        // The outer HUD is the sole consumer; never upload swing metadata to a presenter.
        hud_swing = compiled.hud_swing.or(hud_swing);
        hard_hud_swing = compiled.hard_hud_swing.or(hard_hud_swing);
        hard_bar_swing = compiled.hard_bar_swing.or(hard_bar_swing);
        if !clips.is_empty() {
            sources.push(AnimationArchiveSource {
                archive: archive.to_owned(),
                clips,
            });
        }
    }
    Ok(LoadedAnimations {
        source: AnimationSource {
            archives: sources,
            hud_swing,
            hard_hud_swing,
            hard_bar_swing,
        },
        touch: touch.unwrap_or_else(rbrender::animation::builtin_card_touch),
        pitch: pitch.unwrap_or(rbrender::animation::CARD_PITCH),
        result_layouts,
        warnings,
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
        assert!(loaded.source.role_count() > 0);
        assert!(loaded
            .source
            .hud_swing
            .as_ref()
            .is_some_and(|s| s.len() == 32));
        // The HARD layout ships its own swing and versus-bar samples.
        let hard = loaded
            .source
            .hard_hud_swing
            .as_ref()
            .expect("gmbase_01 body swing");
        let bar = loaded
            .source
            .hard_bar_swing
            .as_ref()
            .expect("gmbase_01 bar swing");
        assert_eq!((hard.len(), bar.len()), (32, 32));
        assert_eq!((hard.at(1), bar.at(1)), (373.65, 374.0));
        for panel in loaded.result_layouts.values() {
            assert!(panel.period >= panel.frames.len());
        }
        for (role, frames) in [
            (rbrender::animation::Role::LifeGaugeYou, 241),
            (rbrender::animation::Role::LifeGaugeRival, 241),
            (rbrender::animation::Role::Danger, 60),
            (rbrender::animation::Role::DangerEff, 60),
        ] {
            let archive = loaded
                .source
                .archives()
                .iter()
                .find(|archive| archive.clips.iter().any(|clip| clip.role == role))
                .unwrap_or_else(|| panic!("{role:?} archive"));
            let assets = decode_archive_assets(archive, &|candidate| candidate == role).unwrap();
            let asset = assets.get(&role).unwrap_or_else(|| panic!("{role:?}"));
            assert_eq!(asset.animation.frame_count(), frames, "{role:?}");
        }
        let archive = loaded
            .source
            .archives()
            .iter()
            .find(|archive| {
                archive
                    .clips
                    .iter()
                    .any(|clip| clip.role == rbrender::animation::Role::Background)
            })
            .expect("background archive");
        let assets = decode_archive_assets(archive, &|role| {
            role == rbrender::animation::Role::Background
        })
        .unwrap();
        let asset = &assets[&rbrender::animation::Role::Background];
        assert_eq!(asset.images.len(), 2);
        assert_eq!(asset.animation.textures.len(), asset.images.len());
        assert!(asset
            .images
            .iter()
            .all(|image| image.pixels.iter().any(|byte| *byte != 0)));

        // Same-archive clips reuse one decoded backing image per texture name so the GPU
        // atlas builder can deduplicate them by pointer.
        let archive = loaded.source.archive("gmbg_00").expect("gmbg_00 archive");
        let assets = decode_archive_assets(archive, &|role| {
            matches!(
                role,
                rbrender::animation::Role::Background | rbrender::animation::Role::BackgroundClear
            )
        })
        .unwrap();
        let mut seen = std::collections::HashMap::new();
        for asset in assets.values() {
            for (name, image) in asset.animation.textures.iter().zip(&asset.images) {
                if let Some(previous) = seen.insert(name.as_str(), image) {
                    assert!(
                        std::sync::Arc::ptr_eq(previous, image),
                        "texture {name} decoded twice"
                    );
                }
            }
        }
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
        let skin = decode_png_rgba(&encoded, "{}").expect("decode");
        assert_eq!((skin.width, skin.height), (4, 2));
        assert_eq!(skin.pixels.len(), 4 * 2 * 4);
        assert_eq!(&skin.pixels[..4], &[255, 0, 0, 255]);
        let source = SkinSource {
            png: encoded,
            manifest_json: "{}".to_owned(),
            width: 4,
            height: 2,
        };
        let decoded = decode_skin(&source).expect("decode source");
        assert_eq!((decoded.width, decoded.height), (4, 2));
        assert_eq!(decoded.pixels, skin.pixels);
    }

    #[test]
    fn expands_rgb_indexed_and_16bit_to_rgba8() {
        // RGB8 -> RGBA8 with opaque alpha.
        let mut rgb = Vec::new();
        {
            let mut encoder = png::Encoder::new(&mut rgb, 2, 1);
            encoder.set_color(png::ColorType::Rgb);
            encoder.set_depth(png::BitDepth::Eight);
            encoder
                .write_header()
                .expect("header")
                .write_image_data(&[10, 20, 30, 40, 50, 60])
                .expect("pixels");
        }
        let decoded_rgb = decode_png_rgba(&rgb, "{}").expect("rgb expands to rgba8");
        assert_eq!(decoded_rgb.pixels, [10, 20, 30, 255, 40, 50, 60, 255]);

        // Indexed palette + tRNS -> straight-alpha RGBA8.
        let mut indexed = Vec::new();
        {
            let mut encoder = png::Encoder::new(&mut indexed, 2, 1);
            encoder.set_color(png::ColorType::Indexed);
            encoder.set_depth(png::BitDepth::One);
            encoder.set_palette(&[11, 120, 209, 98, 42, 18]);
            encoder.set_trns(&[96]);
            encoder
                .write_header()
                .expect("header")
                .write_image_data(&[0x40])
                .expect("pixels");
        }
        let decoded_idx = decode_png_rgba(&indexed, "{}").expect("indexed expands to rgba8");
        assert_eq!(decoded_idx.pixels, [11, 120, 209, 96, 98, 42, 18, 255]);

        // 16-bit GrayscaleAlpha -> 8-bit RGBA8.
        let mut gray16 = Vec::new();
        {
            let mut encoder = png::Encoder::new(&mut gray16, 1, 1);
            encoder.set_color(png::ColorType::GrayscaleAlpha);
            encoder.set_depth(png::BitDepth::Sixteen);
            encoder
                .write_header()
                .expect("header")
                .write_image_data(&[85, 85, 32, 32])
                .expect("pixels");
        }
        let decoded_gray = decode_png_rgba(&gray16, "{}").expect("gray16 expands to rgba8");
        assert_eq!(decoded_gray.pixels, [85, 85, 85, 32]);
    }

    #[test]
    fn load_animations_skips_broken_archive_and_records_warning() {
        let dir = std::env::temp_dir().join(format!("rb-anim-resilience-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("mkdir");
        std::fs::write(dir.join("gmbg_00.anim.json"), "{ not valid json").expect("write");
        let loaded = load_animations(&dir).expect("broken archive must not fail load");
        assert!(loaded.source.archives().is_empty());
        assert_eq!(loaded.warnings.len(), 1);
        assert!(loaded.warnings[0].contains("gmbg_00"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rejects_garbage() {
        assert!(decode_png_rgba(b"not a png", "{}").is_err());
    }
}
