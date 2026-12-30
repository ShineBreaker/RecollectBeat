//! Host-side contention stress test for the mixer.
//!
//! One thread renders small blocks the way an audio callback does while several threads queue
//! sound effects, with no audio device involved. The song occupies the left output channel and
//! the effects the right one, so the left channel is a frame-exact reference: a dropped, repeated
//! or shifted song frame fails the comparison no matter what the producers do, while the right
//! channel shows that the queued effects really reached the output.
//!
//! Everything asserted here is host-side software behaviour. A physical XRun is a device event
//! reported by `Output::xruns()` and cannot be observed without an output stream.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use rbaudio::{Mixer, Pcm};

const RATE: u32 = 48_000;
const CHANNELS: u16 = 2;
/// 32 frames is 0.67 ms at 48 kHz: a deliberately small callback block.
const BLOCK_FRAMES: usize = 32;
/// Rendered callback blocks; 100_000 blocks is 3.2 M frames (67 s of audio) in a few seconds.
const BLOCKS: usize = 100_000;
const SONG_FRAMES: usize = BLOCK_FRAMES * BLOCKS;
const SFX_FRAMES: usize = 96;
const PRODUCERS: usize = 4;
const HOLD_KEY: &str = "hold";
/// Largest tolerated difference between rendered and reference song sample. Neighbouring
/// reference frames differ by roughly 0.1, so a one-frame shift cannot hide inside this.
const TOLERANCE: f32 = 1.0e-6;

/// Deterministic pseudo-random reference sample for one song frame.
fn song_sample(frame: usize) -> f32 {
    let mixed = (frame as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15);
    let value = ((mixed >> 40) as u32) as f32 / 16_777_216.0_f32;
    value * 0.5 - 0.25
}

/// Synthesize a stereo buffer with `left` on the left channel and `right` on the right one.
fn stereo_pcm(
    frames: usize,
    left: impl Fn(usize) -> f32,
    right: impl Fn(usize) -> f32,
) -> Arc<Pcm> {
    let mut samples = Vec::with_capacity(frames * usize::from(CHANNELS));
    for frame in 0..frames {
        samples.push(left(frame));
        samples.push(right(frame));
    }
    Arc::new(Pcm {
        rate: RATE,
        channels: CHANNELS,
        samples,
    })
}

#[test]
fn concurrent_sfx_submission_keeps_song_frames_exact() {
    let mixer = Arc::new(Mixer::new(RATE, CHANNELS));
    mixer.set_song(stereo_pcm(SONG_FRAMES, song_sample, |_| 0.0), 0.0);
    let hit = stereo_pcm(SFX_FRAMES, |_| 0.0, |_| 0.5);
    let hold = stereo_pcm(SFX_FRAMES, |_| 0.0, |_| 0.25);
    assert!(
        mixer.preload_sfx(Arc::clone(&hit)),
        "the hit sound must preload"
    );
    assert!(
        mixer.preload_sfx(Arc::clone(&hold)),
        "the hold loop must preload"
    );
    mixer.play();

    let rendered = Arc::new(AtomicU64::new(0));
    let submitted = Arc::new(AtomicU64::new(0));
    let interleaved = Arc::new(AtomicU64::new(0));
    let finished = Arc::new(AtomicBool::new(false));

    let producers: Vec<_> = (0..PRODUCERS)
        .map(|index| {
            let mixer = Arc::clone(&mixer);
            let hit = Arc::clone(&hit);
            let hold = Arc::clone(&hold);
            let rendered = Arc::clone(&rendered);
            let submitted = Arc::clone(&submitted);
            let interleaved = Arc::clone(&interleaved);
            let finished = Arc::clone(&finished);
            std::thread::spawn(move || {
                let gain = if index.is_multiple_of(2) { 1.0 } else { 0.5 };
                let mut seen = rendered.load(Ordering::Acquire);
                let mut progress = 0u64;
                // Queue one effect before the render loop starts so the very first block already
                // mixes an effect, then keep submitting while the render loop advances.
                mixer.trigger_gain(Arc::clone(&hit), gain);
                submitted.fetch_add(1, Ordering::Relaxed);
                'produce: while !finished.load(Ordering::Relaxed) {
                    loop {
                        let now = rendered.load(Ordering::Acquire);
                        if now != seen {
                            progress += 1;
                            seen = now;
                            break;
                        }
                        if finished.load(Ordering::Relaxed) {
                            break 'produce;
                        }
                        std::hint::spin_loop();
                    }
                    mixer.trigger_gain(Arc::clone(&hit), gain);
                    mixer.trigger_gain(Arc::clone(&hit), gain * 0.5);
                    if index == 0 {
                        mixer.trigger_loop(HOLD_KEY, Arc::clone(&hold), 0.5);
                        mixer.release_loop(HOLD_KEY);
                    } else {
                        mixer.trigger(Arc::clone(&hit));
                    }
                    submitted.fetch_add(3, Ordering::Relaxed);
                }
                interleaved.fetch_add(progress, Ordering::Relaxed);
            })
        })
        .collect();

    // Wait for the producers' first submissions. The spin is bounded by an iteration count, so a
    // producer that failed to start cannot hang the test, and no wall-clock threshold is used.
    let mut spins = 0u64;
    while submitted.load(Ordering::Acquire) < PRODUCERS as u64 && spins < 1_000_000 {
        spins += 1;
        std::hint::spin_loop();
    }

    let channel_count = usize::from(CHANNELS);
    let mut out = vec![0.0f32; BLOCK_FRAMES * channel_count];
    let mut right_peak = 0.0f32;
    let mut audible_blocks = 0u64;
    let mut slowest_block = Duration::ZERO;
    let started = Instant::now();
    for block in 0..BLOCKS {
        let block_started = Instant::now();
        let report = mixer.render(&mut out);
        slowest_block = slowest_block.max(block_started.elapsed());

        let first_frame = (block * BLOCK_FRAMES) as u64;
        assert_eq!(
            report.start_frame, first_frame,
            "block {block} rendered from the wrong stream frame"
        );
        assert!(report.playing, "block {block} rendered while paused");

        let mut block_peak = 0.0f32;
        for (offset, frame) in out.chunks_exact(channel_count).enumerate() {
            let position = first_frame + offset as u64;
            let expected = song_sample(position as usize).tanh();
            let left = frame[0];
            assert!(
                (left - expected).abs() <= TOLERANCE,
                "block {block} frame {position}: left channel {left} is not song frame {expected}"
            );
            let right = frame[1];
            assert!(
                right.is_finite(),
                "block {block} frame {position}: right channel is not finite"
            );
            block_peak = block_peak.max(right.abs());
        }
        right_peak = right_peak.max(block_peak);
        if block_peak > 0.2 {
            audible_blocks += 1;
        }
        rendered.fetch_add(1, Ordering::Release);
    }
    finished.store(true, Ordering::Release);
    let render_total = started.elapsed();
    for producer in producers {
        producer.join().expect("a producer thread panicked");
    }

    let submitted = submitted.load(Ordering::Acquire);
    let interleaved = interleaved.load(Ordering::Acquire);
    assert!(
        submitted >= PRODUCERS as u64,
        "only {submitted} effects were queued"
    );
    assert!(
        interleaved > 0,
        "no producer saw the render loop advance while it was queueing effects"
    );
    assert!(
        audible_blocks > 0 && right_peak > 0.2,
        "queued effects never reached the output: {audible_blocks} audible blocks, peak {right_peak}"
    );
    assert_eq!(
        mixer.position_frames(),
        SONG_FRAMES as u64,
        "the transport did not advance by exactly the rendered blocks"
    );
    assert!(mixer.is_playing(), "the transport stopped during the run");

    // Debug statistics only; nothing below is asserted. They describe host-side software timing
    // (the render call itself), not device behaviour: physical XRuns are reported by
    // `Output::xruns()` on a real stream and cannot appear in a device-free test.
    println!(
        "host mixer contention: blocks={BLOCKS} block_frames={BLOCK_FRAMES} \
         submissions={submitted} interleaved_blocks={interleaved} audible_blocks={audible_blocks} \
         right_peak={right_peak:.3} slowest_block={slowest_block:?} render_total={render_total:?} \
         (host software timing only; physical XRuns are device events)"
    );
}
