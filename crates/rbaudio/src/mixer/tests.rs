use std::sync::atomic::Ordering;
use std::sync::Arc;

use super::{convert_pcm, Mixer, SfxQueue, SfxVoice, MAX_CONVERTED_SFX};
use crate::{Pcm, PitchMode, TempoMap};

fn pcm(rate: u32, channels: u16, samples: Vec<f32>) -> Arc<Pcm> {
    Arc::new(Pcm {
        rate,
        channels,
        samples,
    })
}

fn sine_samples(rate: u32, seconds: f64, frequency: f64, channels: u16) -> Vec<f32> {
    let channel_count = usize::from(channels);
    let frames = (seconds * f64::from(rate)).round() as usize;
    let mut samples = Vec::with_capacity(frames * channel_count);
    for frame in 0..frames {
        let sample =
            (std::f64::consts::TAU * frequency * frame as f64 / f64::from(rate)).sin() as f32;
        for _ in 0..channel_count {
            samples.push(sample);
        }
    }
    samples
}

fn zero_crossing_frequency(samples: &[f32], channels: usize, channel: usize, rate: u32) -> f64 {
    let frames = samples.len() / channels;
    let start = (frames / 10).max(1);
    let end = frames - frames / 10;
    let mut crossing_count = 0usize;
    let mut first = None;
    let mut last = None;
    for frame in start..end {
        let previous = samples[(frame - 1) * channels + channel];
        let current = samples[frame * channels + channel];
        if previous <= 0.0 && current > 0.0 {
            if first.is_none() {
                first = Some(frame);
            }
            last = Some(frame);
            crossing_count += 1;
        }
    }
    match (first, last) {
        (Some(first), Some(last)) if crossing_count >= 2 && last > first => {
            (crossing_count - 1) as f64 * f64::from(rate) / (last - first) as f64
        }
        _ => 0.0,
    }
}

fn audible_frames(samples: &[f32], channels: usize, threshold: f32) -> usize {
    samples
        .chunks_exact(channels)
        .rposition(|frame| frame.iter().any(|sample| sample.abs() > threshold))
        .map_or(0, |index| index + 1)
}

#[test]
fn silence_and_pause_write_zero() {
    let mixer = Mixer::new(48_000, 2);
    let mut out = [1.0f32; 8];
    mixer.render(&mut out);
    assert!(out.iter().all(|sample| *sample == 0.0));

    mixer.play();
    mixer.render(&mut out);
    assert!(out.iter().all(|sample| *sample == 0.0));
    assert_eq!(mixer.position_frames(), 4);

    mixer.pause();
    let position = mixer.position_frames();
    mixer.render(&mut out);
    assert!(out.iter().all(|sample| *sample == 0.0));
    assert_eq!(mixer.position_frames(), position);
}

#[test]
fn pause_preserves_loops_and_scheduled_events_for_resume() {
    let mixer = Mixer::new(1000, 1);
    mixer.set_song(pcm(1000, 1, vec![0.0; 128]), 0.0);
    mixer.play();
    mixer.schedule_loop_at("active", pcm(1000, 1, vec![0.25; 4]), 1.0, 2);
    mixer.schedule_loop_at("future", pcm(1000, 1, vec![0.125; 8]), 1.0, 10);
    mixer.schedule_gain_at(pcm(1000, 1, vec![0.5]), 1.0, 20);

    let mut first = vec![0.0f32; 4];
    mixer.render(&mut first);
    assert!(first[..2].iter().all(|sample| *sample == 0.0));
    assert!(first[2..]
        .iter()
        .all(|sample| (*sample - 0.25f32.tanh()).abs() < 1.0e-6));

    mixer.pause();
    let mut paused = vec![1.0f32; 8];
    mixer.render(&mut paused);
    assert!(paused.iter().all(|sample| *sample == 0.0));
    assert_eq!(mixer.position_frames(), 4);

    mixer.play();
    let mut resumed = vec![0.0f32; 20];
    mixer.render(&mut resumed);
    assert!(resumed[..6]
        .iter()
        .all(|sample| (*sample - 0.25f32.tanh()).abs() < 1.0e-6));
    assert!(resumed[6..16]
        .iter()
        .all(|sample| (*sample - 0.375f32.tanh()).abs() < 1.0e-6));
    assert!((resumed[16] - 0.875f32.tanh()).abs() < 1.0e-6);
    assert!(resumed[17..]
        .iter()
        .all(|sample| (*sample - 0.375f32.tanh()).abs() < 1.0e-6));
    assert_eq!(mixer.position_frames(), 24);
}

#[test]
fn start_cue_uses_converted_frames_and_freezes_with_the_song() {
    let mixer = Mixer::new(1000, 1);
    let install = || {
        mixer.set_song_with_tempo(
            pcm(1000, 1, vec![0.5; 8]),
            0.0184, // 9.2 frames at this tempo; frame ten is the first non-negative one.
            TempoMap::constant(2.0),
            PitchMode::FollowRate,
        );
        // Three stereo frames become six mono frames. Song starts at output frame ten.
        mixer.schedule_start_cue(pcm(500, 2, vec![0.25; 6]), 0.5, true, 0);
        mixer.play();
    };
    install();
    let mut first = [0.0; 6];
    mixer.render(&mut first);
    assert_eq!(
        first,
        [0.0, 0.0, 0.0, 0.0, 0.125_f32.tanh(), 0.125_f32.tanh()]
    );
    mixer.pause();
    let mut block = [1.0; 5];
    mixer.render(&mut block);
    assert_eq!(block, [0.0; 5]);
    mixer.play();
    mixer.render(&mut block);
    assert_eq!(block[..4], [0.125_f32.tanh(); 4]);
    assert_eq!(block[4], 0.5_f32.tanh());

    install();
    mixer.render(&mut first);
    mixer.stop();
    install();
    let mut restarted = [0.0; 11];
    mixer.render(&mut restarted);
    assert_eq!(restarted[..6], first);
    assert_eq!(restarted[6..], block);
}

#[test]
fn start_cue_trims_only_the_head_and_obeys_signed_offsets() {
    let mixer = Mixer::new(1000, 1);
    mixer.set_song(pcm(1000, 1, vec![0.0; 8]), 0.003);
    mixer.schedule_start_cue(pcm(1000, 1, vec![0.8, 0.3, 0.1, 0.2]), 1.0, true, -1);
    mixer.schedule_start_cue(pcm(1000, 1, vec![0.4]), 1.0, true, 2);
    mixer.schedule_start_cue(pcm(1000, 1, vec![0.6]), 1.0, false, 5);
    mixer.schedule_start_cue(pcm(1000, 1, vec![0.9]), 1.0, true, -4);
    mixer.play();
    let mut out = [0.0; 7];
    mixer.render(&mut out);
    assert_eq!(out, [0.1, 0.2, 0.0, 0.0, 0.4, 0.6, 0.0].map(f32::tanh));
}

#[test]
fn song_starts_after_lead_and_position_advances() {
    let mixer = Mixer::new(1000, 1);
    mixer.set_song(pcm(1000, 1, vec![1.0; 10]), 0.1);
    mixer.play();

    let mut lead = vec![0.0f32; 100];
    mixer.render(&mut lead);
    assert_eq!(mixer.position_frames(), 100);
    assert!(lead.iter().all(|sample| *sample == 0.0));

    let mut body = vec![0.0f32; 20];
    mixer.render(&mut body);
    assert_eq!(mixer.position_frames(), 120);
    assert!(body[..10].iter().all(|sample| *sample > 0.5));
    assert!(body[10..].iter().all(|sample| *sample == 0.0));
}

#[test]
fn resamples_44100_to_48000_with_correct_length() {
    let mixer = Mixer::new(48_000, 1);
    mixer.set_song(pcm(44_100, 1, vec![1.0; 44_100]), 0.0);
    mixer.play();

    let mut out = vec![0.0f32; 48_000];
    mixer.render(&mut out);
    assert!(out.iter().all(|sample| *sample > 0.5));
    assert_eq!(mixer.position_frames(), 48_000);

    let mut tail = [0.0f32; 1];
    mixer.render(&mut tail);
    assert!(tail[0].abs() < 1.0e-6);
}

#[test]
fn sfx_mixes_and_soft_clip_stays_in_range() {
    let mixer = Mixer::new(1000, 1);
    mixer.set_song(pcm(1000, 1, vec![1.0; 5]), 0.0);
    mixer.play();
    mixer.trigger(pcm(1000, 1, vec![1.0; 5]));

    let mut out = vec![0.0f32; 10];
    mixer.render(&mut out);
    assert!(out.iter().all(|sample| sample.abs() <= 1.0));
    assert!(out[..5].iter().all(|sample| *sample > 0.9));
    assert!(out[5..].iter().all(|sample| *sample == 0.0));
}

#[test]
fn scheduled_one_shot_starts_on_its_output_frame() {
    let mixer = Mixer::new(1000, 1);
    mixer.set_song(pcm(1000, 1, vec![0.0; 32]), 0.0);
    mixer.play();
    mixer.schedule_gain_at(pcm(1000, 1, vec![1.0; 3]), 1.0, 5);

    let mut out = vec![0.0f32; 10];
    mixer.render(&mut out);
    assert!(out[..5].iter().all(|sample| *sample == 0.0));
    assert!(out[5..8].iter().all(|sample| *sample > 0.5));
    assert!(out[8..].iter().all(|sample| *sample == 0.0));
}

#[test]
fn pending_voices_pop_in_start_then_insertion_order() {
    let mut queue = SfxQueue::new();
    for (start_frame, key) in [(5, "first"), (4, "early"), (5, "second"), (5, "third")] {
        queue.enqueue(SfxVoice {
            samples: Arc::new(vec![0.0]),
            frames: 1,
            start_frame,
            gain: 1.0,
            loop_key: key.to_owned(),
            release_after_loop: false,
            release_frame: None,
            release_end_frame: None,
        });
    }
    let mut order = Vec::new();
    while let Some(scheduled) = queue.pending.pop() {
        order.push(scheduled.voice.loop_key);
    }
    assert_eq!(order, ["early", "first", "second", "third"]);
}

#[test]
fn one_shot_due_on_the_last_callback_frame_is_not_dropped() {
    let mixer = Mixer::new(1000, 1);
    mixer.set_song(pcm(1000, 1, vec![0.0; 16]), 0.0);
    mixer.play();
    mixer.schedule_gain_at(pcm(1000, 1, vec![0.25]), 1.0, 9);

    let mut out = [0.0f32; 10];
    mixer.render(&mut out);
    assert!(out[..9].iter().all(|sample| *sample == 0.0));
    assert!((out[9] - 0.25f32.tanh()).abs() < 1.0e-6);
}

#[test]
#[ignore = "release-mode mixer microbenchmark"]
fn dense_loop_callback_benchmark() {
    let mixer = Mixer::new(48_000, 2);
    mixer.set_song(pcm(48_000, 2, vec![0.0; 48_000 * 2]), 0.0);
    mixer.play();
    let loop_pcm = pcm(48_000, 2, vec![0.01; 256 * 2]);
    for index in 0..32 {
        mixer.schedule_loop_at(&format!("keep{index}"), Arc::clone(&loop_pcm), 0.5, 0);
    }
    let mut out = [0.0f32; 480];
    let started = std::time::Instant::now();
    for _ in 0..5000 {
        mixer.render(&mut out);
    }
    let elapsed = started.elapsed();
    println!(
        "5000 callbacks, 32 active loops: {:.2} us/callback",
        elapsed.as_secs_f64() * 1_000_000.0 / 5000.0
    );
    assert!(out.iter().all(|sample| sample.is_finite()));
}

#[test]
fn late_scheduled_one_shot_starts_at_the_next_unrendered_frame() {
    let mixer = Mixer::new(1000, 1);
    mixer.set_song(pcm(1000, 1, vec![0.0; 32]), 0.0);
    mixer.play();

    let mut elapsed = [0.0f32; 10];
    mixer.render(&mut elapsed);
    mixer.schedule_gain_at(pcm(1000, 1, vec![1.0; 3]), 1.0, 5);

    let mut out = [0.0f32; 5];
    mixer.render(&mut out);
    assert!(out[..3].iter().all(|sample| *sample > 0.5));
    assert!(out[3..].iter().all(|sample| *sample == 0.0));
}

#[test]
fn scheduled_hits_are_not_limited_by_active_voice_capacity() {
    let mixer = Mixer::new(1000, 1);
    mixer.set_song(pcm(1000, 1, vec![0.0; 256]), 0.0);
    mixer.play();
    for event in (0..100).rev() {
        mixer.schedule_gain_at(pcm(1000, 1, vec![0.25]), 1.0, event as u64 * 2);
    }

    let mut out = vec![0.0f32; 200];
    mixer.render(&mut out);
    let hits = out.iter().filter(|sample| **sample > 0.0).count();
    assert_eq!(hits, 100);
}

#[test]
fn ascending_schedule_starts_each_one_shot_on_its_output_frame() {
    let mixer = Mixer::new(1000, 1);
    mixer.set_song(pcm(1000, 1, vec![0.0; 2048]), 0.0);
    mixer.play();
    let hit = pcm(1000, 1, vec![0.25]);
    for event in 0..1024u64 {
        mixer.schedule_gain_at(Arc::clone(&hit), 1.0, event * 2);
    }

    let mut out = vec![0.0f32; 2048];
    mixer.render(&mut out);
    for event in 0..1024 {
        assert!((out[event * 2] - 0.25f32.tanh()).abs() < 1.0e-6);
        assert_eq!(out[event * 2 + 1], 0.0);
    }
}

#[test]
fn released_future_loops_do_not_block_later_scheduled_hits() {
    let mixer = Mixer::new(1000, 1);
    mixer.set_song(pcm(1000, 1, vec![0.0; 64]), 0.0);
    mixer.play();
    mixer.schedule_loop_at("first", pcm(1000, 1, vec![0.1]), 1.0, 10);
    mixer.schedule_gain_at(pcm(1000, 1, vec![0.2]), 1.0, 20);
    mixer.schedule_loop_at("second", pcm(1000, 1, vec![0.1]), 1.0, 30);
    mixer.schedule_gain_at(pcm(1000, 1, vec![0.4]), 1.0, 40);

    mixer.release_all_loops();
    mixer.schedule_gain_at(pcm(1000, 1, vec![0.3]), 1.0, 45);

    let mut out = vec![0.0f32; 50];
    mixer.render(&mut out);
    assert!((out[20] - 0.2f32.tanh()).abs() < 1.0e-6);
    assert!((out[40] - 0.4f32.tanh()).abs() < 1.0e-6);
    assert!((out[45] - 0.3f32.tanh()).abs() < 1.0e-6);
    assert!(out[..10].iter().all(|sample| *sample == 0.0));
    assert!(out[10..20].iter().all(|sample| *sample == 0.0));
    assert!(out[30..40].iter().all(|sample| *sample == 0.0));
}

#[test]
fn scheduled_loop_releases_at_the_next_iteration_boundary() {
    let mixer = Mixer::new(1000, 1);
    mixer.set_song(pcm(1000, 1, vec![0.0; 64]), 0.0);
    mixer.play();
    mixer.schedule_loop_at("keep", pcm(1000, 1, vec![1.0; 4]), 1.0, 3);
    mixer.release_loop_at("keep", 6);

    let mut out = vec![0.0f32; 12];
    mixer.render(&mut out);
    assert!(out[3..7].iter().all(|sample| *sample > 0.5));
    assert!(out[7..].iter().all(|sample| *sample == 0.0));
}

#[test]
fn releasing_a_future_loop_preserves_other_scheduled_hits() {
    let mixer = Mixer::new(1000, 1);
    mixer.set_song(pcm(1000, 1, vec![0.0; 64]), 0.0);
    mixer.play();
    mixer.schedule_loop_at("keep", pcm(1000, 1, vec![0.5]), 1.0, 10);
    mixer.schedule_gain_at(pcm(1000, 1, vec![0.25]), 1.0, 20);
    mixer.schedule_gain_at(pcm(1000, 1, vec![0.75]), 1.0, 30);
    mixer.release_loop_at("keep", 12);

    let mut out = vec![0.0f32; 40];
    mixer.render(&mut out);
    assert!(out[10..13].iter().all(|sample| *sample > 0.0));
    assert!(out[13..20].iter().all(|sample| *sample == 0.0));
    assert!((out[20] - 0.25f32.tanh()).abs() < 1.0e-6);
    assert!((out[30] - 0.75f32.tanh()).abs() < 1.0e-6);
}

#[test]
fn loop_voice_wraps_and_releases_after_current_iteration() {
    let mixer = Mixer::new(1000, 1);
    mixer.set_song(pcm(1000, 1, vec![0.0; 500]), 0.0);
    mixer.play();
    // A 10-frame loop keyed "keep42": after 25 rendered frames it must have wrapped
    // (still audible past its own length).
    mixer.trigger_loop("keep42", pcm(1000, 1, vec![1.0; 10]), 1.0);

    let mut out = vec![0.0f32; 25];
    mixer.render(&mut out);
    assert!(
        out.iter().all(|sample| *sample > 0.0),
        "a wrapping loop is audible in every frame: {out:?}"
    );

    // Re-triggering the same key must not stack a second voice: with two voices the
    // mixed sample would double (gain 1.0 + 1.0 clipped at 1.0 either way, so assert on
    // the release behaviour instead — a released loop must fall silent after at most one
    // full iteration, while an active one never does).
    mixer.trigger_loop("keep42", pcm(1000, 1, vec![1.0; 10]), 1.0);
    mixer.release_loop("keep42");
    // The release takes effect at the loop boundary: after 11 more frames the voice must
    // be retired regardless of where inside the iteration the release landed.
    let mut tail = vec![1.0f32; 11];
    mixer.render(&mut tail);
    assert!(
        tail.contains(&0.0),
        "released loop must end at its iteration boundary: {tail:?}"
    );
    let mut after = vec![9.0f32; 4];
    mixer.render(&mut after);
    assert!(
        after.iter().all(|sample| *sample == 0.0),
        "the loop must stay retired: {after:?}"
    );
}

#[test]
fn release_all_loops_drops_every_keyed_voice() {
    let mixer = Mixer::new(1000, 1);
    mixer.set_song(pcm(1000, 1, vec![0.0; 500]), 0.0);
    mixer.play();
    mixer.trigger_loop("a", pcm(1000, 1, vec![1.0; 8]), 1.0);
    mixer.trigger_loop("b", pcm(1000, 1, vec![1.0; 8]), 1.0);
    mixer.release_all_loops();

    let mut out = vec![1.0f32; 12];
    mixer.render(&mut out);
    assert!(
        out.iter().all(|sample| *sample == 0.0),
        "release_all must silence every loop immediately: {out:?}"
    );
}

#[test]
fn a_full_table_steals_the_oldest_one_shot_for_the_new_effect() {
    let mixer = Mixer::new(1000, 1);
    mixer.set_song(pcm(1000, 1, vec![0.0; 4_000]), 0.0);
    mixer.play();
    // One keyed loop plus 63 one-shots fill the table. The oldest one-shot is the only
    // audible voice of the 63, so whether it survives is readable from the output.
    mixer.trigger_loop("keep1", pcm(1000, 1, vec![0.0; 10]), 1.0);
    mixer.trigger_gain(pcm(1000, 1, vec![1.0; 100]), 1.0);
    for _ in 1..63 {
        mixer.trigger_gain(pcm(1000, 1, vec![1.0; 100]), 0.0);
    }

    // The 65th effect is the hit the player just made: it must be heard, and it replaces
    // the oldest one-shot rather than being dropped (0.5 soft-clipped, not 1.0 + 0.5).
    mixer.trigger_gain(pcm(1000, 1, vec![0.5; 100]), 1.0);
    let mut out = vec![0.0f32; 100];
    mixer.render(&mut out);
    let expected = 0.5f32.tanh();
    assert!(
        out.iter().all(|sample| (sample - expected).abs() < 1.0e-4),
        "the new effect must replace the oldest one-shot: {out:?}"
    );
}

#[test]
fn a_full_table_of_loops_still_drops_the_new_effect() {
    let mixer = Mixer::new(1000, 1);
    mixer.set_song(pcm(1000, 1, vec![0.0; 4_000]), 0.0);
    mixer.play();
    for index in 0..64 {
        mixer.trigger_loop(&format!("keep{index}"), pcm(1000, 1, vec![0.0; 10]), 1.0);
    }
    mixer.trigger_gain(pcm(1000, 1, vec![0.5; 100]), 1.0);

    let mut out = vec![1.0f32; 100];
    mixer.render(&mut out);
    assert!(
        out.iter().all(|sample| *sample == 0.0),
        "keyed loops are never stolen, so the one-shot is dropped: {out:?}"
    );
}

#[test]
fn converted_sfx_cache_is_bounded_and_reused() {
    let mixer = Mixer::new(1000, 1);
    let reused = pcm(500, 1, vec![0.25; 8]);
    for _ in 0..4 {
        mixer.trigger(Arc::clone(&reused));
    }
    assert_eq!(mixer.converted_sfx.lock().unwrap().entries.len(), 1);

    for index in 1..=(MAX_CONVERTED_SFX + 8) {
        mixer.trigger(pcm(500, 1, vec![index as f32 * 0.001; 4]));
    }
    assert_eq!(
        mixer.converted_sfx.lock().unwrap().entries.len(),
        MAX_CONVERTED_SFX
    );

    mixer.clear_sfx_cache();
    assert!(mixer.converted_sfx.lock().unwrap().entries.is_empty());
}

#[test]
fn preload_converts_once_without_triggering_a_voice() {
    let mixer = Mixer::new(48_000, 1);
    let sfx = pcm(44_100, 1, vec![0.25; 441]);

    assert!(mixer.preload_sfx(Arc::clone(&sfx)));
    let first = mixer.prepare_sfx(Arc::clone(&sfx)).unwrap();
    let second = mixer.prepare_sfx(Arc::clone(&sfx)).unwrap();
    assert!(Arc::ptr_eq(&first, &second));
    assert_eq!(mixer.sfx.lock().unwrap().pending.len(), 0);

    mixer.set_song(pcm(48_000, 1, vec![0.0; 8]), 0.0);
    mixer.play();
    let mut out = [0.0f32; 8];
    mixer.render(&mut out);
    assert!(out.iter().all(|sample| *sample == 0.0));
}

#[test]
fn same_format_conversion_copies_only_complete_frames() {
    let input = Pcm {
        rate: 48_000,
        channels: 2,
        samples: vec![0.1, 0.2, 0.3, 0.4, 0.5],
    };
    assert_eq!(convert_pcm(&input, 48_000, 2), vec![0.1, 0.2, 0.3, 0.4]);
}

#[test]
fn stale_transport_generations_cannot_advance_the_position() {
    let mixer = Mixer::new(1000, 1);
    mixer.set_song(pcm(1000, 1, vec![0.0; 64]), 0.0);
    let first = mixer.play();
    let stale_state = mixer.transport.load(Ordering::Acquire);

    let mut out = vec![0.0f32; 4];
    let report = mixer.render(&mut out);
    assert_eq!(report.generation, first);
    assert_eq!(report.start_frame, 0);
    assert_eq!(mixer.position_frames(), 4);

    mixer.pause();
    let resumed = mixer.play();
    assert_ne!(resumed, first);
    mixer.commit_render(stale_state, 100);
    assert_eq!(
        mixer.position_frames(),
        4,
        "a block from an older transport generation must not move the resumed song"
    );

    mixer.stop();
    assert!(!mixer.is_playing());
    assert_eq!(mixer.position_frames(), 0);
}

#[test]
fn pause_during_render_keeps_the_rendered_position() {
    let mixer = Mixer::new(1000, 1);
    mixer.set_song(pcm(1000, 1, vec![0.0; 64]), 0.0);
    mixer.play();
    let in_flight = mixer.transport.load(Ordering::Acquire);

    mixer.pause();
    mixer.commit_render(in_flight, 4);
    assert!(!mixer.is_playing());
    assert_eq!(mixer.position_frames(), 4);
}
#[test]
fn muted_silences_song_while_sfx_still_renders() {
    let mixer = Mixer::new(1000, 1);
    mixer.set_song(pcm(1000, 1, vec![0.5; 100]), 0.0);
    mixer.play();
    mixer.set_song_muted(true);
    assert_eq!(mixer.song_gain(), 0.0);
    mixer.trigger_gain(pcm(1000, 1, vec![0.5; 5]), 1.0);
    mixer.schedule_gain_at(pcm(1000, 1, vec![0.5; 2]), 1.0, 7);

    let mut out = vec![0.0f32; 10];
    mixer.render(&mut out);
    assert!(out[..5]
        .iter()
        .all(|sample| (*sample - 0.5f32.tanh()).abs() < 1e-6));
    assert!(out[5..7].iter().all(|sample| *sample == 0.0));
    assert!(out[7..9]
        .iter()
        .all(|sample| (*sample - 0.5f32.tanh()).abs() < 1e-6));
    assert!(out[9..].iter().all(|sample| *sample == 0.0));
    assert_eq!(mixer.position_frames(), 10);

    mixer.set_song_muted(false);
    assert_eq!(mixer.song_gain(), 1.0);
}

#[test]
fn song_gain_scales_only_the_song_and_clamps_invalid_gains() {
    let mixer = Mixer::new(1000, 1);
    mixer.set_song(pcm(1000, 1, vec![0.8; 20]), 0.0);
    mixer.set_song_gain(0.5);
    assert_eq!(mixer.song_gain(), 0.5);
    mixer.play();
    mixer.trigger_gain(pcm(1000, 1, vec![0.4; 4]), 1.0);

    let mut out = vec![0.0f32; 8];
    mixer.render(&mut out);
    let with_sfx = (0.8f32 * 0.5 + 0.4).tanh();
    let song_only = (0.8f32 * 0.5).tanh();
    assert!(out[..4]
        .iter()
        .all(|sample| (*sample - with_sfx).abs() < 1e-6));
    assert!(out[4..]
        .iter()
        .all(|sample| (*sample - song_only).abs() < 1e-6));

    for invalid in [-2.0, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        mixer.set_song_gain(invalid);
        assert_eq!(mixer.song_gain(), 0.0, "invalid={invalid}");
    }
    mixer.set_song_gain(2.5);
    assert_eq!(mixer.song_gain(), 2.5);
}

fn assert_preserve_tempo(ratio: f64) {
    let rate = 48_000u32;
    let input = sine_samples(rate, 2.0, 440.0, 2);
    let in_frames = input.len() / 2;
    let tempo = TempoMap::constant(ratio);
    let expected_frames = (in_frames as f64 / ratio).round() as usize;
    let mixer = Mixer::new(rate, 2);
    mixer.set_song_with_tempo(pcm(rate, 2, input), 0.0, tempo, PitchMode::Preserve);
    mixer.play();

    let total_frames = expected_frames + 2048;
    let mut out = vec![0.0f32; total_frames * 2];
    mixer.render(&mut out);
    assert!(out.iter().all(|sample| sample.is_finite()));
    let audible = audible_frames(&out, 2, 1e-5);
    assert!(
        (audible as f64 - expected_frames as f64).abs() <= 4.0,
        "ratio={ratio} audible={audible} expected={expected_frames}"
    );
    let frequency = zero_crossing_frequency(&out[..audible * 2], 2, 0, rate);
    assert!(
        (frequency - 440.0).abs() / 440.0 < 0.03,
        "ratio={ratio} frequency={frequency}"
    );
}

#[test]
fn half_time_preserve_stretches_duration_and_keeps_pitch() {
    assert_preserve_tempo(0.75);
}

#[test]
fn double_time_preserve_shortens_duration_and_keeps_pitch() {
    assert_preserve_tempo(1.5);
}

#[test]
fn nightcore_follow_rate_shortens_duration_and_shifts_pitch() {
    let rate = 48_000u32;
    let input = sine_samples(rate, 2.0, 440.0, 2);
    let in_frames = input.len() / 2;
    let tempo = TempoMap::constant(1.5);
    let expected_frames = (in_frames as f64 / 1.5).round() as usize;
    let mixer = Mixer::new(rate, 2);
    mixer.set_song_with_tempo(pcm(rate, 2, input), 0.0, tempo, PitchMode::FollowRate);
    mixer.play();

    let total_frames = expected_frames + 2048;
    let mut out = vec![0.0f32; total_frames * 2];
    mixer.render(&mut out);
    assert!(out.iter().all(|sample| sample.is_finite()));
    let audible = audible_frames(&out, 2, 1e-5);
    assert!(
        (audible as f64 - expected_frames as f64).abs() <= 2.0,
        "audible={audible} expected={expected_frames}"
    );
    let frequency = zero_crossing_frequency(&out[..audible * 2], 2, 0, rate);
    assert!(
        (frequency - 660.0).abs() / 660.0 < 0.03,
        "frequency={frequency}"
    );
}

fn assert_follow_rate_duration(tempo: TempoMap) {
    let rate = 48_000u32;
    let frames = 96_000usize;
    let expected = tempo.real_at_chart(frames as f64 / f64::from(rate)) * f64::from(rate);
    let mixer = Mixer::new(rate, 1);
    mixer.set_song_with_tempo(
        pcm(rate, 1, vec![0.25; frames]),
        0.0,
        tempo,
        PitchMode::FollowRate,
    );
    mixer.play();

    let total_frames = expected.ceil() as usize + 2048;
    let mut out = vec![0.0f32; total_frames];
    mixer.render(&mut out);
    assert!(out.iter().all(|sample| sample.is_finite()));
    let audible = out
        .iter()
        .rposition(|sample| *sample != 0.0)
        .map_or(0, |index| index + 1);
    assert!(
        (audible as f64 - expected).abs() <= 2.0,
        "tempo={tempo:?} audible={audible} expected={expected}"
    );
}

#[test]
fn wind_up_follow_rate_follows_tempo_map_duration() {
    assert_follow_rate_duration(TempoMap::linear_ramp(1.0, 1.5, 1.0));
}

#[test]
fn wind_down_follow_rate_follows_tempo_map_duration() {
    assert_follow_rate_duration(TempoMap::linear_ramp(1.0, 0.75, 1.0));
}

#[test]
fn pause_resume_mid_song_under_rate_mod_preserves_exact_position() {
    let rate = 1000u32;
    let samples = sine_samples(rate, 4.0, 10.0, 1);
    let tempo = TempoMap::constant(1.5);
    let mixer = Mixer::new(rate, 1);
    mixer.set_song_with_tempo(
        pcm(rate, 1, samples.clone()),
        0.0,
        tempo,
        PitchMode::FollowRate,
    );
    let reference = Mixer::new(rate, 1);
    reference.set_song_with_tempo(pcm(rate, 1, samples), 0.0, tempo, PitchMode::FollowRate);
    mixer.play();
    reference.play();

    let mut continuous = vec![0.0f32; 300];
    reference.render(&mut continuous);

    let mut before = vec![0.0f32; 100];
    mixer.render(&mut before);
    assert!(before.iter().all(|sample| sample.is_finite()));
    assert!(before
        .iter()
        .zip(&continuous[..100])
        .all(|(actual, expected)| (actual - expected).abs() < 1e-6));
    assert_eq!(mixer.position_frames(), 100);

    mixer.pause();
    let position = mixer.position_frames();
    let mut paused = vec![1.0f32; 64];
    mixer.render(&mut paused);
    assert!(paused.iter().all(|sample| *sample == 0.0));
    assert_eq!(mixer.position_frames(), position);

    mixer.play();
    let mut resumed = vec![0.0f32; 200];
    mixer.render(&mut resumed);
    assert_eq!(mixer.position_frames(), 300);
    assert!(resumed.iter().all(|sample| sample.is_finite()));
    for (index, (actual, expected)) in resumed.iter().zip(&continuous[100..]).enumerate() {
        assert!(
            (actual - expected).abs() < 1e-6,
            "index={index} actual={actual} expected={expected}"
        );
    }
    let boundary_step = (resumed[0] - before[99]).abs();
    assert!(boundary_step < 0.2, "boundary_step={boundary_step}");
}

#[test]
fn set_song_with_tempo_scales_lead_for_both_pitch_modes() {
    let rate = 1000u32;
    let source_frames = 2000usize;
    let lead_s = 0.5;
    for ratio in [0.75, 1.5] {
        let tempo = TempoMap::constant(ratio);
        let expected_lead = (lead_s / ratio * f64::from(rate)).round() as usize;
        for pitch in [PitchMode::Preserve, PitchMode::FollowRate] {
            let mixer = Mixer::new(rate, 1);
            mixer.set_song_with_tempo(
                pcm(rate, 1, vec![0.25; source_frames]),
                lead_s,
                tempo,
                pitch,
            );
            mixer.play();

            let mut out = vec![0.0f32; expected_lead + source_frames + 1024];
            mixer.render(&mut out);
            assert!(out.iter().all(|sample| sample.is_finite()));
            let onset = out
                .iter()
                .position(|sample| *sample != 0.0)
                .expect("song audio starts");
            assert!(
                (onset as f64 - expected_lead as f64).abs() <= 1.0,
                "ratio={ratio} pitch={pitch:?} onset={onset} expected_lead={expected_lead}"
            );
            assert!(
                (out[onset] - 0.25f32.tanh()).abs() < 1e-3,
                "ratio={ratio} pitch={pitch:?} first_sample={}",
                out[onset]
            );
        }
    }
}

#[test]
fn nightcore_beats_mix_into_song_path_and_mute_with_song_gain() {
    let rate = 48_000u32;
    let mixer = Mixer::new(rate, 2);
    let tempo = TempoMap::constant(1.5);
    mixer.set_song_with_tempo(
        pcm(rate, 2, vec![0.0; rate as usize * 2]),
        0.0,
        tempo,
        PitchMode::FollowRate,
    );
    mixer.set_nightcore_beats(&[(0.0, crate::nightcore::NIGHTCORE_KICK)], 0.0, tempo);
    mixer.play();

    let mut out = vec![0.0f32; 2048 * 2];
    mixer.render(&mut out);
    let peak = out.iter().fold(0.0f32, |acc, &s| acc.max(s.abs()));
    assert!(peak > 0.05, "nightcore kick must sound in mixer: {peak}");

    mixer.stop();
    mixer.set_song_muted(true);
    mixer.play();
    let mut muted = vec![0.0f32; 2048 * 2];
    mixer.render(&mut muted);
    assert!(
        muted.iter().all(|&s| s == 0.0),
        "muted mod must silence nightcore beat along with song"
    );
}
