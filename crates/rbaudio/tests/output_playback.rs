use std::sync::Arc;
use std::time::{Duration, Instant};

use rbaudio::{Mixer, Output, Pcm};

#[test]
#[ignore = "requires a working audio output device"]
fn desktop_playback_reports_monotonic_anchors() {
    const RATE: u32 = 48_000;
    const CHANNELS: u16 = 2;
    const DURATION_S: f64 = 1.0;
    const LEAD_S: f64 = 0.05;

    let frames = (DURATION_S * f64::from(RATE)).round() as usize;
    let mut samples = Vec::with_capacity(frames * usize::from(CHANNELS));
    for frame in 0..frames {
        let value = (2.0 * std::f32::consts::PI * 440.0 * frame as f32 / RATE as f32).sin() * 0.2;
        for _ in 0..CHANNELS {
            samples.push(value);
        }
    }

    let mixer = Arc::new(Mixer::new(RATE, CHANNELS));
    let output = Output::open(Arc::clone(&mixer)).expect("open audio output");
    mixer.set_song(
        Arc::new(Pcm {
            rate: RATE,
            channels: CHANNELS,
            samples,
        }),
        LEAD_S,
    );
    mixer.play();

    let expected = ((DURATION_S + LEAD_S) * f64::from(RATE)).round() as u64;
    let deadline = Instant::now() + Duration::from_secs(4);
    let mut last_frames = None;
    let mut last_ns = None;
    let mut anchors = 0usize;

    while Instant::now() < deadline && mixer.position_frames() < expected {
        if let Some(anchor) = output.anchor() {
            if let Some(previous) = last_frames {
                assert!(
                    anchor.frames_submitted >= previous,
                    "frames_submitted went backwards"
                );
            }
            if let Some(previous) = last_ns {
                assert!(anchor.playback_ns >= previous, "playback_ns went backwards");
            }
            last_frames = Some(anchor.frames_submitted);
            last_ns = Some(anchor.playback_ns);
            anchors += 1;
        }
        std::thread::sleep(Duration::from_millis(10));
    }

    let position = mixer.position_frames();
    let latency = output.latency_frames();
    mixer.stop();

    assert!(anchors > 0, "no output callback anchors observed");
    assert!(
        position >= expected,
        "position_frames {position} < expected {expected}"
    );
    println!("anchors={anchors}, position_frames={position}, latency_frames={latency:?}");
}
