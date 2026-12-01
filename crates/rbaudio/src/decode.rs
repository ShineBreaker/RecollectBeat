use std::fs::File;
use std::path::Path;

use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::DecoderOptions;
use symphonia::core::errors::Error;
use symphonia::core::formats::FormatOptions;
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;

use crate::{AudioError, Pcm};

/// Decode an OGG/Vorbis or PCM WAV file into interleaved `f32` samples.
///
/// The returned channel count is exactly the container's channel count. No channel conversion or
/// resampling happens here; [`crate::Mixer`] does that when the song or effect is installed.
pub fn decode_file(path: &Path) -> Result<Pcm, AudioError> {
    let file = File::open(path)
        .map_err(|error| AudioError::Decode(format!("open {}: {error}", path.display())))?;
    let source = MediaSourceStream::new(Box::new(file), Default::default());

    let mut hint = Hint::new();
    if let Some(extension) = path.extension().and_then(|value| value.to_str()) {
        hint.with_extension(extension);
    }

    let probed = symphonia::default::get_probe()
        .format(
            &hint,
            source,
            &FormatOptions::default(),
            &MetadataOptions::default(),
        )
        .map_err(|error| AudioError::Decode(format!("probe {}: {error}", path.display())))?;
    let mut format = probed.format;
    let track = format.default_track().ok_or_else(|| {
        AudioError::Decode(format!("no default audio track in {}", path.display()))
    })?;
    let track_id = track.id;
    let mut decoder = symphonia::default::get_codecs()
        .make(&track.codec_params, &DecoderOptions::default())
        .map_err(|error| AudioError::Decode(format!("decoder {}: {error}", path.display())))?;

    let mut rate = None;
    let mut channels = None;
    let mut samples = Vec::new();

    loop {
        let packet = match format.next_packet() {
            Ok(packet) => packet,
            Err(Error::IoError(error)) if error.kind() == std::io::ErrorKind::UnexpectedEof => {
                break
            }
            Err(Error::ResetRequired) => {
                return Err(AudioError::Decode(format!(
                    "chained OGG stream reset is not supported: {}",
                    path.display()
                )));
            }
            Err(error) => {
                return Err(AudioError::Decode(format!(
                    "read {}: {error}",
                    path.display()
                )));
            }
        };

        if packet.track_id() != track_id {
            continue;
        }

        match decoder.decode(&packet) {
            Ok(audio) => {
                let spec = *audio.spec();
                let current_rate = spec.rate;
                let current_channels = spec.channels.count() as u16;
                if current_rate == 0 || current_channels == 0 {
                    return Err(AudioError::Decode(format!(
                        "invalid audio spec in {}: {} Hz, {} channels",
                        path.display(),
                        current_rate,
                        current_channels
                    )));
                }
                if let (Some(known_rate), Some(known_channels)) = (rate, channels) {
                    if (known_rate, known_channels) != (current_rate, current_channels) {
                        return Err(AudioError::Decode(format!(
                            "audio format changed mid-stream in {}",
                            path.display()
                        )));
                    }
                } else {
                    rate = Some(current_rate);
                    channels = Some(current_channels);
                }

                let mut buffer = SampleBuffer::<f32>::new(audio.capacity() as u64, spec);
                buffer.copy_interleaved_ref(audio);
                samples.extend_from_slice(buffer.samples());
            }
            // A corrupt packet is recoverable: skip it and keep decoding.
            Err(Error::DecodeError(_)) => continue,
            Err(Error::IoError(error)) if error.kind() == std::io::ErrorKind::UnexpectedEof => {
                break
            }
            Err(error) => {
                return Err(AudioError::Decode(format!(
                    "decode {}: {error}",
                    path.display()
                )));
            }
        }
    }

    let rate = rate.ok_or_else(|| {
        AudioError::Decode(format!("no audio samples decoded from {}", path.display()))
    })?;
    let channels = channels.ok_or_else(|| {
        AudioError::Decode(format!("no channel layout decoded from {}", path.display()))
    })?;
    if samples.is_empty() {
        return Err(AudioError::Decode(format!(
            "empty audio stream: {}",
            path.display()
        )));
    }

    Ok(Pcm {
        rate,
        channels,
        samples,
    })
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    use super::decode_file;

    fn temp_path(extension: &str) -> PathBuf {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system clock before epoch")
            .as_nanos();
        std::env::temp_dir().join(format!(
            "rbaudio-{}-{stamp}.{extension}",
            std::process::id()
        ))
    }

    fn wav_16_bit(rate: u32, channels: u16, samples: &[i16]) -> Vec<u8> {
        let data_len = std::mem::size_of_val(samples) as u32;
        let block_align = channels * std::mem::size_of::<i16>() as u16;
        let byte_rate = rate * u32::from(block_align);
        let mut bytes = Vec::with_capacity(44 + data_len as usize);
        bytes.extend_from_slice(b"RIFF");
        bytes.extend_from_slice(&(36 + data_len).to_le_bytes());
        bytes.extend_from_slice(b"WAVEfmt ");
        bytes.extend_from_slice(&16u32.to_le_bytes());
        bytes.extend_from_slice(&1u16.to_le_bytes());
        bytes.extend_from_slice(&channels.to_le_bytes());
        bytes.extend_from_slice(&rate.to_le_bytes());
        bytes.extend_from_slice(&byte_rate.to_le_bytes());
        bytes.extend_from_slice(&block_align.to_le_bytes());
        bytes.extend_from_slice(&16u16.to_le_bytes());
        bytes.extend_from_slice(b"data");
        bytes.extend_from_slice(&data_len.to_le_bytes());
        for sample in samples {
            bytes.extend_from_slice(&sample.to_le_bytes());
        }
        bytes
    }

    #[test]
    fn decodes_16_bit_pcm_wav() {
        let path = temp_path("wav");
        let bytes = wav_16_bit(8000, 2, &[i16::MIN, 16384, i16::MAX, 0]);
        std::fs::write(&path, bytes).expect("write test wav");

        let pcm = decode_file(&path).expect("decode test wav");
        let _ = std::fs::remove_file(&path);

        assert_eq!(pcm.rate, 8000);
        assert_eq!(pcm.channels, 2);
        assert_eq!(pcm.samples.len(), 4);
        assert!((pcm.samples[0] + 1.0).abs() < 1.0e-4);
        assert!((pcm.samples[1] - 0.5).abs() < 1.0e-4);
        assert!((pcm.samples[2] - 1.0).abs() < 1.0e-4);
        assert!(pcm.samples[3].abs() < 1.0e-4);
    }

    #[test]
    fn decodes_vorbis_from_env() {
        let Some(path) = std::env::var_os("RB_TEST_OGG") else {
            println!("skip: RB_TEST_OGG is not set");
            return;
        };
        let path = PathBuf::from(path);
        let pcm = decode_file(&path).unwrap_or_else(|error| {
            panic!("decode RB_TEST_OGG {}: {error}", path.display());
        });
        assert!(pcm.rate > 0);
        assert!(pcm.channels > 0);
        assert!(!pcm.samples.is_empty());
    }
}
