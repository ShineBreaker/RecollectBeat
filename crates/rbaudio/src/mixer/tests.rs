use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use super::render_state::{PendingEntry, PendingHeap, Voice, SAMPLE_SLOTS};
use super::ring::CommandRing;
use super::{convert_pcm, key_id, Mixer, MAX_CONVERTED_SFX, REALTIME_CAPACITY};
use crate::{Pcm, PitchMode, TempoMap};

/// 堆分配探针：只统计「正在被登记的测试线程」的分配/释放次数。
///
/// 回调路径的零分配与零堆释放都靠它验证；其他线程（并行跑的别的测试）的分配不计入。
mod alloc_probe {
    use std::alloc::{GlobalAlloc, Layout, System};
    use std::cell::Cell;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::{Mutex, MutexGuard};

    thread_local! {
        static TRACKING: Cell<bool> = const { Cell::new(false) };
    }

    static ALLOCATIONS: AtomicU64 = AtomicU64::new(0);
    static DEALLOCATIONS: AtomicU64 = AtomicU64::new(0);
    static REALLOCATIONS: AtomicU64 = AtomicU64::new(0);
    /// 同一时刻只允许一个测试持有统计权，避免两个受监控线程互相污染计数。
    static TRACK: Mutex<()> = Mutex::new(());

    fn note(counter: &AtomicU64) {
        if TRACKING.try_with(Cell::get).unwrap_or(false) {
            counter.fetch_add(1, Ordering::Relaxed);
        }
    }

    struct Probe;

    // SAFETY: 只做计数转发，未改动 `System` 的分配语义。
    unsafe impl GlobalAlloc for Probe {
        unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
            note(&ALLOCATIONS);
            unsafe { System.alloc(layout) }
        }

        unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
            note(&ALLOCATIONS);
            unsafe { System.alloc_zeroed(layout) }
        }

        unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
            note(&DEALLOCATIONS);
            unsafe { System.dealloc(pointer, layout) }
        }

        unsafe fn realloc(&self, pointer: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
            note(&REALLOCATIONS);
            unsafe { System.realloc(pointer, layout, new_size) }
        }
    }

    #[global_allocator]
    static GLOBAL: Probe = Probe;

    /// 统计守卫：构造时清空计数并开始登记当前线程，析构时停止登记。
    pub(super) struct Counting {
        _guard: MutexGuard<'static, ()>,
    }

    impl Counting {
        pub(super) fn start() -> Self {
            let guard = match TRACK.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            ALLOCATIONS.store(0, Ordering::Relaxed);
            DEALLOCATIONS.store(0, Ordering::Relaxed);
            REALLOCATIONS.store(0, Ordering::Relaxed);
            TRACKING.with(|flag| flag.set(true));
            Self { _guard: guard }
        }

        pub(super) fn counts(&self) -> (u64, u64, u64) {
            (
                ALLOCATIONS.load(Ordering::Relaxed),
                DEALLOCATIONS.load(Ordering::Relaxed),
                REALLOCATIONS.load(Ordering::Relaxed),
            )
        }
    }

    impl Drop for Counting {
        fn drop(&mut self) {
            TRACKING.with(|flag| flag.set(false));
        }
    }
}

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

/// 预排程堆的弹出顺序：先按起始帧，再按插入顺序（等价的旧 `BinaryHeap` 语义）。
#[test]
fn pending_voices_pop_in_start_then_insertion_order() {
    let mut heap = PendingHeap::preallocated();
    for (sequence, (start_frame, key)) in [(5, "first"), (4, "early"), (5, "second"), (5, "third")]
        .into_iter()
        .enumerate()
    {
        heap.push(PendingEntry {
            voice: Voice {
                slot: 0,
                frames: 1,
                start_frame,
                gain: 1.0,
                key: key_id(key),
                is_loop: true,
                release_frame: None,
                release_after_loop: false,
                release_end_frame: None,
            },
            sequence: sequence as u64,
        });
    }
    let mut order = Vec::new();
    while let Some(entry) = heap.pop() {
        let key = entry.voice.key;
        let name = ["first", "early", "second", "third"]
            .into_iter()
            .find(|candidate| key_id(candidate) == key)
            .expect("已插入的键");
        order.push(name);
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
    let hit = pcm(1000, 1, vec![0.25]);
    // 引擎的真实顺序：整段排程在 play 之前一次提交（走排程计划，不进实时环）。
    for event in 0..1024u64 {
        mixer.schedule_gain_at(Arc::clone(&hit), 1.0, event * 2);
    }
    mixer.play();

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
    assert_eq!(mixer.lock_control().cache.entries.len(), 1);

    for index in 1..=(MAX_CONVERTED_SFX + 8) {
        mixer.trigger(pcm(500, 1, vec![index as f32 * 0.001; 4]));
    }
    assert_eq!(mixer.lock_control().cache.entries.len(), MAX_CONVERTED_SFX);

    mixer.clear_sfx_cache();
    assert!(mixer.lock_control().cache.entries.is_empty());
}

#[test]
fn preload_converts_once_without_triggering_a_voice() {
    let mixer = Mixer::new(48_000, 1);
    let sfx = pcm(44_100, 1, vec![0.25; 441]);

    assert!(mixer.preload_sfx(Arc::clone(&sfx)));
    let first = mixer.prepare_sfx(&mut mixer.lock_control(), &sfx).unwrap();
    let second = mixer.prepare_sfx(&mut mixer.lock_control(), &sfx).unwrap();
    assert_eq!(first, second);
    assert_eq!(mixer.ring.next_position(), 0, "预加载不应入队任何命令");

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

// ---------------------------------------------------------------------------
// 实时回调约束：零分配、零堆释放、不取控制端锁、命令环有界不静默丢弃、样本槽回收。
// ---------------------------------------------------------------------------

#[test]
fn mixer_stays_send_and_sync() {
    fn assert_send_sync<T: Send + Sync>() {}
    // `Output` 会把 `Arc<Mixer>` 送进音频回调线程，这两个约束是调用方的前置条件。
    assert_send_sync::<Mixer>();
}

#[test]
fn render_never_allocates_or_frees_on_the_heap() {
    let mixer = Mixer::new(48_000, 2);
    mixer.set_song(pcm(48_000, 2, vec![0.2; 48_000 * 2]), 0.0);
    let hit = pcm(48_000, 2, vec![0.4; 96 * 2]);
    let hold = pcm(48_000, 2, vec![0.3; 64 * 2]);
    assert!(mixer.preload_sfx(Arc::clone(&hit)));
    assert!(mixer.preload_sfx(Arc::clone(&hold)));
    mixer.play();

    // 制造在播声部、键控循环、预排程与释放，全部在开始统计之前完成。
    mixer.trigger_gain(Arc::clone(&hit), 1.0);
    mixer.trigger_loop("hold", Arc::clone(&hold), 0.5);
    mixer.schedule_gain_at(Arc::clone(&hit), 0.5, 64);
    mixer.schedule_loop_at("later", Arc::clone(&hold), 0.25, 200);

    let mut out = vec![0.0f32; 96 * 2];
    let counting = alloc_probe::Counting::start();
    for block in 0..20_000u32 {
        if block == 9_000 {
            mixer.pause();
        } else if block == 9_500 {
            mixer.play();
        }
        mixer.render(&mut out);
    }
    let counts = counting.counts();
    drop(counting);

    assert_eq!(
        counts,
        (0, 0, 0),
        "回调路径（分配 / 释放 / 重分配）必须是零：{counts:?}"
    );
    assert!(out.iter().all(|sample| sample.is_finite()));
}

#[test]
fn render_does_not_wait_on_the_control_lock() {
    let mixer = Arc::new(Mixer::new(48_000, 2));
    mixer.set_song(pcm(48_000, 2, vec![0.25; 48_000 * 2]), 0.0);
    mixer.play();

    // 另一个线程长期持有控制端互斥锁：回调必须照常出声，不能等这把锁。
    let (locked_tx, locked_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel::<()>();
    let holder = {
        let mixer = Arc::clone(&mixer);
        std::thread::spawn(move || {
            let _control = mixer.lock_control();
            locked_tx.send(()).expect("通知持锁");
            let _ = release_rx.recv();
        })
    };
    locked_rx.recv().expect("控制端持锁线程启动");

    let (done_tx, done_rx) = mpsc::channel();
    let renderer = {
        let mixer = Arc::clone(&mixer);
        std::thread::spawn(move || {
            let mut out = vec![0.0f32; 480 * 2];
            for _ in 0..64 {
                mixer.render(&mut out);
            }
            done_tx.send(out[0]).expect("回报渲染结果");
        })
    };
    let first_sample = done_rx
        .recv_timeout(Duration::from_secs(5))
        .expect("持锁期间回调仍然必须立即返回，而不是等控制端锁");
    renderer.join().expect("渲染线程");
    release_tx.send(()).expect("放锁");
    holder.join().expect("持锁线程");

    assert!(
        (first_sample - 0.25f32.tanh()).abs() < 1.0e-6,
        "持锁期间还要照常出声：{first_sample}"
    );
    assert_eq!(mixer.position_frames(), 64 * 480);
}

#[test]
fn a_second_concurrent_consumer_leaves_the_callback_state_untouched() {
    let mixer = Mixer::new(1000, 1);
    mixer.set_song(pcm(1000, 1, vec![0.5; 64]), 0.0);
    mixer.play();
    // 模拟「另一个消费者正在渲染」：独占声明已被占用。
    mixer.render_claimed.store(true, Ordering::Release);
    let mut out = [1.0f32; 8];
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| mixer.render(&mut out)));
    mixer.render_claimed.store(false, Ordering::Release);

    if cfg!(debug_assertions) {
        assert!(result.is_err(), "调试构建下并发调用应触发断言");
    } else {
        assert!(result.is_ok());
    }
    assert!(
        out.iter().all(|sample| *sample == 0.0),
        "违背单消费者约束时只写静音"
    );
    assert_eq!(mixer.position_frames(), 0, "违背约束时不得触碰回调独占状态");
}

/// 整曲一万条预排在开播前提交：不丢一条、不阻塞，首尾每个音都按自己的帧出声。
#[test]
fn ten_thousand_prearranged_cues_all_play_in_order() {
    const CUES: u64 = 10_000;
    /// 每条 cue 占两帧（偶数帧命中、奇数帧静音），方便逐帧校验。
    const BLOCK_FRAMES: usize = 1000;
    let mixer = Mixer::new(1000, 1);
    mixer.set_song(pcm(1000, 1, vec![0.0; (CUES * 2) as usize + 64]), 0.0);
    let hit = pcm(1000, 1, vec![0.25]);

    // 开播前一次预排整曲：远超旧的 2048 容量。
    let started = Instant::now();
    for cue in 0..CUES {
        mixer.schedule_gain_at(Arc::clone(&hit), 1.0, cue * 2);
    }
    let schedule_time = started.elapsed();
    assert_eq!(
        mixer.dropped_commands(),
        0,
        "开播前的排程走排程计划，一条都不该丢"
    );
    assert!(
        schedule_time < Duration::from_secs(1),
        "预排不能等回调：{schedule_time:?}"
    );

    mixer.play();
    let mut out = vec![0.0f32; BLOCK_FRAMES];
    let blocks = (CUES * 2) as usize / BLOCK_FRAMES;
    for block in 0..blocks {
        mixer.render(&mut out);
        for (offset, sample) in out.iter().enumerate() {
            let frame = (block * BLOCK_FRAMES + offset) as u64;
            if frame.is_multiple_of(2) && frame / 2 < CUES {
                assert!(
                    (sample - 0.25f32.tanh()).abs() < 1.0e-6,
                    "第 {frame} 帧的预排 cue 丢失：{sample}"
                );
            } else {
                assert_eq!(*sample, 0.0, "第 {frame} 帧不该出声：{sample}");
            }
        }
    }
    assert_eq!(mixer.dropped_commands(), 0);
    println!("预排 {CUES} 条耗时 {schedule_time:?}");
}

/// 长谱预排之后，现场击打仍然立刻插入：不等待、不丢、当块出声。
#[test]
fn live_hits_are_not_blocked_by_a_long_prearranged_chart() {
    const CUES: u64 = 10_000;
    let mixer = Mixer::new(1000, 1);
    mixer.set_song(pcm(1000, 1, vec![0.0; 24_000]), 0.0);
    let chart_hit = pcm(1000, 1, vec![0.25]);
    for cue in 0..CUES {
        mixer.schedule_gain_at(Arc::clone(&chart_hit), 1.0, cue * 2);
    }
    assert_eq!(mixer.dropped_commands(), 0, "长谱不该丢音");
    mixer.play();

    // 把长谱的前半段渲染掉，然后做一次现场击打。
    let mut out = vec![0.0f32; 1000];
    for _ in 0..10 {
        mixer.render(&mut out);
    }
    let live = pcm(1000, 1, vec![0.5]);
    let started = Instant::now();
    mixer.trigger_gain(Arc::clone(&live), 1.0);
    let call_time = started.elapsed();
    assert!(
        call_time < Duration::from_secs(1),
        "现场击打不能被预排挡住：{call_time:?}"
    );
    assert_eq!(mixer.dropped_commands(), 0, "现场击打不该被丢弃");

    let mut block = vec![0.0f32; 1000];
    mixer.render(&mut block);
    // 第 10000 帧：既有长谱里那条 cue（0.25），也有刚打下去的现场音（0.5）。
    let expected = (0.25f32 + 0.5).tanh();
    assert!(
        (block[0] - expected).abs() < 1.0e-5,
        "现场击打与长谱必须在同一块到达：{} != {expected}",
        block[0]
    );
    assert_eq!(block[1], 0.0, "现场音只有一帧");
    println!("现场击打提交耗时 {call_time:?}");
}

/// 实时环灌满时控制端立刻返回并记账，绝不阻塞调用线程（旧实现每次等 100 ms）。
#[test]
fn a_full_realtime_ring_rejects_without_waiting_and_records_the_drop() {
    let mixer = Mixer::new(1000, 1);
    mixer.set_song(pcm(1000, 1, vec![0.0; 4096]), 0.0);
    mixer.play();
    let hit = pcm(1000, 1, vec![0.25; 64]);
    for _ in 0..REALTIME_CAPACITY {
        mixer.trigger_gain(Arc::clone(&hit), 1.0);
    }
    assert_eq!(mixer.dropped_commands(), 0, "容量内的实时命令不应被丢弃");

    let started = Instant::now();
    mixer.trigger_gain(Arc::clone(&hit), 1.0);
    let waited = started.elapsed();
    assert!(
        waited < Duration::from_millis(20),
        "环满必须立刻返回，不等待：{waited:?}"
    );
    assert_eq!(
        mixer.dropped_commands(),
        1,
        "被放弃的命令必须可观测，不能静默丢弃"
    );

    // 已经入环的命令照常出声（先到的那批在第一块就到期）。
    let mut out = vec![0.0f32; 64];
    mixer.render(&mut out);
    assert!(
        out.iter().all(|sample| sample.abs() > 0.2),
        "入环的实时命令必须播出：{out:?}"
    );
}

/// 排程计划跨暂停/恢复保持：暂停期间既不丢条目也不重复播放。
#[test]
fn a_prearranged_chart_survives_pause_and_resume() {
    let mixer = Mixer::new(1000, 1);
    mixer.set_song(pcm(1000, 1, vec![0.0; 64]), 0.0);
    let hit = pcm(1000, 1, vec![0.25]);
    for cue in 0..4u64 {
        mixer.schedule_gain_at(Arc::clone(&hit), 1.0, 4 + cue * 4);
    }
    mixer.play();

    let mut out = vec![0.0f32; 6];
    mixer.render(&mut out);
    assert!(out[..4].iter().all(|sample| *sample == 0.0));
    assert!((out[4] - 0.25f32.tanh()).abs() < 1.0e-6);

    mixer.pause();
    let mut paused = vec![1.0f32; 4];
    mixer.render(&mut paused);
    assert!(paused.iter().all(|sample| *sample == 0.0));
    assert_eq!(mixer.position_frames(), 6);

    mixer.play();
    let mut resumed = vec![0.0f32; 10];
    mixer.render(&mut resumed);
    // 恢复后覆盖输出帧 [6, 16)：帧 8 与帧 12 的排程仍然按自己的帧生效。
    assert_eq!(resumed[0], 0.0);
    assert!(
        (resumed[2] - 0.25f32.tanh()).abs() < 1.0e-6,
        "帧 8 的排程在恢复后丢失：{resumed:?}"
    );
    assert_eq!(resumed[4], 0.0);
    assert!(
        (resumed[6] - 0.25f32.tanh()).abs() < 1.0e-6,
        "帧 12 的排程在恢复后丢失：{resumed:?}"
    );
    assert_eq!(mixer.dropped_commands(), 0);
}

/// 开播前预排的循环也会被 `release_all_loops` 作废，同一计划里的一次性音效不受影响。
#[test]
fn release_all_loops_discards_loops_already_in_the_plan() {
    let mixer = Mixer::new(1000, 1);
    mixer.set_song(pcm(1000, 1, vec![0.0; 64]), 0.0);
    mixer.schedule_loop_at("a", pcm(1000, 1, vec![1.0; 8]), 1.0, 10);
    mixer.schedule_loop_at("b", pcm(1000, 1, vec![0.5; 8]), 1.0, 20);
    mixer.schedule_gain_at(pcm(1000, 1, vec![0.25]), 1.0, 30);
    mixer.play();
    // 开播即停止全部循环：计划里还没起播的循环同样必须作废。
    mixer.release_all_loops();

    let mut out = vec![0.0f32; 40];
    mixer.render(&mut out);
    assert!(
        out[..30].iter().all(|sample| *sample == 0.0),
        "作废的循环不能出声：{out:?}"
    );
    assert!(
        (out[30] - 0.25f32.tanh()).abs() < 1.0e-6,
        "一次性排程不受影响"
    );
}

#[test]
fn sample_slots_are_reclaimed_once_voices_retire() {
    let mixer = Mixer::new(1000, 1);
    mixer.set_song(pcm(1000, 1, vec![0.0; 4096]), 0.0);
    mixer.play();
    // 每轮用独立的 Pcm（不同的缓存键），并让声部完整播完。
    for _ in 0..400 {
        let sfx = pcm(1000, 1, vec![0.25; 2]);
        mixer.schedule_gain_at(sfx, 1.0, mixer.position_frames());
        let mut block = [0.0f32; 4];
        mixer.render(&mut block);
        assert!(
            (block[0] - 0.25f32.tanh()).abs() < 1.0e-6,
            "每轮的音效都必须真的播出来"
        );
    }
    assert_eq!(mixer.dropped_commands(), 0, "槽位回收正常时不应丢音效");

    // 换声库时的下一次控制端调用会顺带把最后一次淘汰的槽位也回收掉。
    mixer.release_all_loops();
    let control = mixer.lock_control();
    let occupied = control.slots.iter().filter(|slot| slot.is_some()).count();
    assert!(
        occupied <= MAX_CONVERTED_SFX,
        "缓存与在播声部之外的样本槽必须回收：occupied={occupied}"
    );
    assert_eq!(occupied, MAX_CONVERTED_SFX, "缓存本身仍然占满上限");
    assert!(occupied < SAMPLE_SLOTS);
}

#[test]
fn command_ring_reports_capacity_and_survives_a_full_turn() {
    let ring = CommandRing::new(4);
    assert_eq!(ring.capacity(), 4);
    let command = super::ring::Command::one_shot(1, 2, 3, 0.5);
    for _ in 0..4 {
        assert!(ring.try_push(&command).is_some());
    }
    assert!(ring.try_push(&command).is_none(), "满队列必须报告失败");
    for position in 0..4u64 {
        let (popped, item) = ring.pop().expect("队列里的命令");
        assert_eq!(popped, position);
        assert_eq!(item.kind(), super::ring::KIND_ONE_SHOT);
        assert_eq!(item.slot(), 1);
        assert_eq!(item.frames(), 2);
        assert_eq!(item.frame(), 3);
        assert_eq!(item.gain(), 0.5);
    }
    assert!(ring.pop().is_none(), "队列已空");
    assert!(
        ring.try_push(&command).is_some(),
        "腾空后可以继续入队（环绕）"
    );
}

/// 一个线程按小回调块渲染，多个线程并发排队音效（无音频设备）。
///
/// 歌曲占左声道、音效占右声道，左声道因此是逐帧精确的参照：无论生产者怎么并发，
/// 丢帧、重复或错位都会立刻失败，而右声道证明排队的音效真的到达了输出。
///
/// 这里断言的都是主机端软件行为：物理 XRun 是设备事件，由 `Output::xruns()` 报告，
/// 没有输出流时观测不到。
#[test]
fn concurrent_sfx_submission_keeps_song_frames_exact() {
    const RATE: u32 = 48_000;
    const CHANNELS: u16 = 2;
    /// 32 帧在 48 kHz 下是 0.67 ms：刻意取小的回调块。
    const BLOCK_FRAMES: usize = 32;
    /// 100_000 块 = 3.2 M 帧（约 67 s 音频）。
    const BLOCKS: usize = 100_000;
    const SONG_FRAMES: usize = BLOCK_FRAMES * BLOCKS;
    const SFX_FRAMES: usize = 96;
    const PRODUCERS: usize = 4;
    const HOLD_KEY: &str = "hold";
    /// 容忍的最大误差：相邻参照帧相差约 0.1，所以一帧错位藏不进来。
    const TOLERANCE: f32 = 1.0e-6;

    fn song_sample(frame: usize) -> f32 {
        let mixed = (frame as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let value = ((mixed >> 40) as u32) as f32 / 16_777_216.0_f32;
        value * 0.5 - 0.25
    }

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
                // 渲染循环启动前先排一个音效，保证第一块就已经在混音效。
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

    // 等生产者各自完成第一次提交。自旋有上限，起不来的生产者不会挂住测试，也不用墙钟阈值。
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

    // 下面只是诊断统计，不做断言：它们描述主机端软件时序（渲染调用本身），不是设备行为；
    // 物理 XRun 由 `Output::xruns()` 在真实输出流上报告，无设备测试看不到。
    println!(
        "host mixer contention: blocks={BLOCKS} block_frames={BLOCK_FRAMES} \
         submissions={submitted} interleaved_blocks={interleaved} audible_blocks={audible_blocks} \
         right_peak={right_peak:.3} slowest_block={slowest_block:?} render_total={render_total:?} \
         dropped={} (host software timing only; physical XRuns are device events)",
        mixer.dropped_commands()
    );
}

#[test]
fn bug_demo_long_schedule_before_start() {}
