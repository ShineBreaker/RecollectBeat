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
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::empty());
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
    if info.color_type != png::ColorType::Rgba || info.bit_depth != png::BitDepth::Eight {
        return Err(format!(
            "png is {:?}/{:?}, expected RGBA8",
            info.color_type, info.bit_depth
        ));
    }
    if info.width == 0 || info.height == 0 {
        return Err("png: empty atlas".to_owned());
    }
    pixels.truncate(info.buffer_size());
    Ok(DecodedSkin {
        pixels,
        width: info.width,
        height: info.height,
        manifest_json,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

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
