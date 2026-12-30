//! Low-overhead play-path telemetry: the Phase 0 feedback loop for hit latency and stutter.
//!
//! Every recorder is a relaxed atomic update over fixed-size storage — no allocation, no lock
//! and no log call on the hot path. The render thread calls [`log_if_due`] once per presented
//! frame; every [`LOG_INTERVAL_NS`] it prints one summary line and starts a new window. The
//! same numbers are exposed as JSON for the debug dump.
//!
//! Latency semantics the counters measure (all host-tested):
//! - `touch_due_wait`: how long a pointer event waits for the logic step that owns it, i.e.
//!   `time_at_frame(due_frame) - event.time_s`. This is the 60 Hz sampling floor, not a bug in
//!   the tracker: `due_frame` rounds up while `Playback::advance_to` rounds down, so a press
//!   inside a step cannot be applied before the next step boundary.
//! - `touch_to_sim`: wall-clock time from the hardware timestamp to the `advance` that consumed
//!   the event. It includes the due-frame wait plus whatever blocked the render thread.
//! - `render_cpu`: wall-clock time spent inside `Renderer::render` for a presented frame.
//! - `render_acquire`: the part of `render_cpu` spent acquiring the surface texture.
//! - `skipped_frames`: logic steps the cursor jumped over without a frame of their own.
//! - `hud_under_uploads`: behind-notes HUD snapshots uploaded from Compose.
//! - `audio_xruns`: output stream errors reported by the audio callback.

use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};

/// Log target of the summary line; `android_logger` prints it under the `RecollectBeat` tag.
pub const LOG_TARGET: &str = "rbtelemetry";
/// Interval between two summary lines, in `CLOCK_MONOTONIC` nanoseconds.
pub const LOG_INTERVAL_NS: u128 = 2_000_000_000;
/// Bucket `k` counts samples in `[2^k, 2^(k+1))` microseconds; 32 buckets reach ~35 minutes.
const BUCKETS: usize = 32;
/// Sentinel for "no summary line printed yet"; 0 is a valid `CLOCK_MONOTONIC` value.
const NO_LOG_YET: u64 = u64::MAX;

/// Fixed-size atomic latency histogram with exact count, sum and maximum.
pub struct Histogram {
    buckets: [AtomicU32; BUCKETS],
    count: AtomicU64,
    sum_us: AtomicU64,
    max_us: AtomicU64,
}

/// Read-only view of one histogram.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct HistogramSummary {
    pub samples: u64,
    pub avg_ms: f64,
    pub max_ms: f64,
}

impl HistogramSummary {
    /// Compact `n=.. avg=..ms max=..ms` text for the logcat line.
    pub fn text(&self) -> String {
        if self.samples == 0 {
            return "n=0".to_owned();
        }
        format!(
            "n={} avg={:.1}ms max={:.1}ms",
            self.samples, self.avg_ms, self.max_ms
        )
    }
}

impl Default for Histogram {
    fn default() -> Histogram {
        Histogram::new()
    }
}

impl Histogram {
    pub const fn new() -> Histogram {
        Histogram {
            buckets: [const { AtomicU32::new(0) }; BUCKETS],
            count: AtomicU64::new(0),
            sum_us: AtomicU64::new(0),
            max_us: AtomicU64::new(0),
        }
    }

    /// Record one sample in microseconds.
    pub fn record_us(&self, us: u64) {
        let bucket = (u64::BITS - 1 - us.max(1).leading_zeros()) as usize;
        self.buckets[bucket.min(BUCKETS - 1)].fetch_add(1, Ordering::Relaxed);
        self.count.fetch_add(1, Ordering::Relaxed);
        self.sum_us.fetch_add(us, Ordering::Relaxed);
        self.max_us.fetch_max(us, Ordering::Relaxed);
    }

    /// Record one sample in milliseconds; negative and non-finite values clamp to zero.
    pub fn record_ms(&self, ms: f64) {
        let us = if ms.is_finite() && ms > 0.0 {
            (ms * 1000.0) as u64
        } else {
            0
        };
        self.record_us(us);
    }

    pub fn summary(&self) -> HistogramSummary {
        let samples = self.count.load(Ordering::Relaxed);
        if samples == 0 {
            return HistogramSummary::default();
        }
        HistogramSummary {
            samples,
            avg_ms: self.sum_us.load(Ordering::Relaxed) as f64 / samples as f64 / 1000.0,
            max_ms: self.max_us.load(Ordering::Relaxed) as f64 / 1000.0,
        }
    }

    /// Clear the window; called only by the single render thread that logs it.
    fn reset(&self) {
        for bucket in &self.buckets {
            bucket.store(0, Ordering::Relaxed);
        }
        self.count.store(0, Ordering::Relaxed);
        self.sum_us.store(0, Ordering::Relaxed);
        self.max_us.store(0, Ordering::Relaxed);
    }
}

/// All play-path counters and histograms. [`TELEMETRY`] is the process-wide instance.
pub struct Telemetry {
    frames: AtomicU64,
    skipped_frames: AtomicU64,
    hud_under_uploads: AtomicU64,
    touch_due_wait: Histogram,
    touch_to_sim: Histogram,
    render_cpu: Histogram,
    render_acquire: Histogram,
    /// `CLOCK_MONOTONIC` nanoseconds of the last summary line.
    last_log_ns: AtomicU64,
    /// Output stream error count already reported, so the line can print the window delta.
    reported_xruns: AtomicU64,
}

/// Read-only view of the counters, used by the debug dump.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct TelemetrySummary {
    pub frames: u64,
    pub skipped_frames: u64,
    pub hud_under_uploads: u64,
    pub touch_due_wait: HistogramSummary,
    pub touch_to_sim: HistogramSummary,
    pub render_cpu: HistogramSummary,
    pub render_acquire: HistogramSummary,
}

impl Default for Telemetry {
    fn default() -> Telemetry {
        Telemetry::new()
    }
}

impl Telemetry {
    pub const fn new() -> Telemetry {
        Telemetry {
            frames: AtomicU64::new(0),
            skipped_frames: AtomicU64::new(0),
            hud_under_uploads: AtomicU64::new(0),
            touch_due_wait: Histogram::new(),
            touch_to_sim: Histogram::new(),
            render_cpu: Histogram::new(),
            render_acquire: Histogram::new(),
            last_log_ns: AtomicU64::new(NO_LOG_YET),
            reported_xruns: AtomicU64::new(0),
        }
    }

    pub fn record_frame(&self) {
        self.frames.fetch_add(1, Ordering::Relaxed);
    }

    pub fn record_skipped_frames(&self, frames: u64) {
        if frames > 0 {
            self.skipped_frames.fetch_add(frames, Ordering::Relaxed);
        }
    }

    pub fn record_hud_under_upload(&self) {
        self.hud_under_uploads.fetch_add(1, Ordering::Relaxed);
    }

    pub fn record_touch_due_wait_ms(&self, ms: f64) {
        self.touch_due_wait.record_ms(ms);
    }

    pub fn record_touch_to_sim_ms(&self, ms: f64) {
        self.touch_to_sim.record_ms(ms);
    }

    pub fn record_render_cpu_ms(&self, ms: f64) {
        self.render_cpu.record_ms(ms);
    }

    pub fn record_render_acquire_ms(&self, ms: f64) {
        self.render_acquire.record_ms(ms);
    }

    /// JSON snapshot of the current window.
    pub fn json(&self) -> String {
        let summary = self.summary();
        serde_json::json!({
            "frames": summary.frames,
            "skipped_frames": summary.skipped_frames,
            "hud_under_uploads": summary.hud_under_uploads,
            "touch_due_wait": histogram_json(&summary.touch_due_wait),
            "touch_to_sim": histogram_json(&summary.touch_to_sim),
            "render_cpu": histogram_json(&summary.render_cpu),
            "render_acquire": histogram_json(&summary.render_acquire),
        })
        .to_string()
    }

    pub fn summary(&self) -> TelemetrySummary {
        TelemetrySummary {
            frames: self.frames.load(Ordering::Relaxed),
            skipped_frames: self.skipped_frames.load(Ordering::Relaxed),
            hud_under_uploads: self.hud_under_uploads.load(Ordering::Relaxed),
            touch_due_wait: self.touch_due_wait.summary(),
            touch_to_sim: self.touch_to_sim.summary(),
            render_cpu: self.render_cpu.summary(),
            render_acquire: self.render_acquire.summary(),
        }
    }

    /// Print the window summary when `now_ns` is at least [`LOG_INTERVAL_NS`] past the last one,
    /// then start a new window. The first call only opens the window. Returns whether a line was
    /// printed.
    pub fn log_if_due(&self, now_ns: u128, audio_xruns: u64) -> bool {
        let now = u64::try_from(now_ns).unwrap_or(u64::MAX);
        let last = self.last_log_ns.load(Ordering::Relaxed);
        if last == NO_LOG_YET {
            // The first call only opens the window; the first line comes one interval later.
            self.last_log_ns.store(now, Ordering::Relaxed);
            return false;
        }
        if now.saturating_sub(last) < LOG_INTERVAL_NS as u64 {
            return false;
        }
        self.last_log_ns.store(now, Ordering::Relaxed);
        let summary = self.summary();
        let previous_xruns = self.reported_xruns.swap(audio_xruns, Ordering::Relaxed);
        let xruns_delta = audio_xruns.saturating_sub(previous_xruns);
        log::info!(
            target: LOG_TARGET,
            "frames={} skipped={} hud_under_uploads={} audio_xruns={}(+{}) \
             touch_due_wait {} | touch_to_sim {} | render_cpu {} | render_acquire {}",
            summary.frames,
            summary.skipped_frames,
            summary.hud_under_uploads,
            audio_xruns,
            xruns_delta,
            summary.touch_due_wait.text(),
            summary.touch_to_sim.text(),
            summary.render_cpu.text(),
            summary.render_acquire.text(),
        );
        self.frames.store(0, Ordering::Relaxed);
        self.skipped_frames.store(0, Ordering::Relaxed);
        self.hud_under_uploads.store(0, Ordering::Relaxed);
        self.touch_due_wait.reset();
        self.touch_to_sim.reset();
        self.render_cpu.reset();
        self.render_acquire.reset();
        true
    }
}

/// The process-wide instance used by the render thread and the session.
pub static TELEMETRY: Telemetry = Telemetry::new();

pub fn record_frame() {
    TELEMETRY.record_frame();
}

pub fn record_skipped_frames(frames: u64) {
    TELEMETRY.record_skipped_frames(frames);
}

pub fn record_hud_under_upload() {
    TELEMETRY.record_hud_under_upload();
}

pub fn record_touch_due_wait_ms(ms: f64) {
    TELEMETRY.record_touch_due_wait_ms(ms);
}

pub fn record_touch_to_sim_ms(ms: f64) {
    TELEMETRY.record_touch_to_sim_ms(ms);
}

pub fn record_render_cpu_ms(ms: f64) {
    TELEMETRY.record_render_cpu_ms(ms);
}

pub fn record_render_acquire_ms(ms: f64) {
    TELEMETRY.record_render_acquire_ms(ms);
}

pub fn log_if_due(now_ns: u128, audio_xruns: u64) -> bool {
    TELEMETRY.log_if_due(now_ns, audio_xruns)
}

fn histogram_json(value: &HistogramSummary) -> serde_json::Value {
    serde_json::json!({
        "samples": value.samples,
        "avg_ms": value.avg_ms,
        "max_ms": value.max_ms,
    })
}

/// JSON snapshot for `Command::DebugDump`.
pub fn json() -> String {
    TELEMETRY.json()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn histogram_reports_count_average_and_maximum() {
        let histogram = Histogram::new();
        assert_eq!(histogram.summary(), HistogramSummary::default());
        assert_eq!(histogram.summary().text(), "n=0");
        histogram.record_ms(2.0);
        histogram.record_ms(4.0);
        let summary = histogram.summary();
        assert_eq!(summary.samples, 2);
        assert!((summary.avg_ms - 3.0).abs() < 1e-9);
        assert!((summary.max_ms - 4.0).abs() < 1e-9);
        assert_eq!(summary.text(), "n=2 avg=3.0ms max=4.0ms");
        // Non-finite and negative samples clamp to zero instead of poisoning the sum.
        histogram.record_ms(f64::NAN);
        histogram.record_ms(-1.0);
        let summary = histogram.summary();
        assert_eq!(summary.samples, 4);
        assert!((summary.avg_ms - 1.5).abs() < 1e-9);
    }

    #[test]
    fn histogram_buckets_cover_every_sample_size_without_allocating() {
        let histogram = Histogram::new();
        for us in [0, 1, 999, 1_000, 16_667, 120_000, 10_000_000] {
            histogram.record_us(us);
        }
        let samples: u32 = histogram
            .buckets
            .iter()
            .map(|bucket| bucket.load(Ordering::Relaxed))
            .sum();
        assert_eq!(samples, 7);
        assert_eq!(histogram.summary().samples, 7);
        assert!((histogram.summary().max_ms - 10_000.0).abs() < 1e-9);
    }

    #[test]
    fn summary_line_waits_for_the_window_and_then_starts_a_new_one() {
        let telemetry = Telemetry::new();
        telemetry.record_frame();
        telemetry.record_skipped_frames(2);
        telemetry.record_hud_under_upload();
        telemetry.record_touch_due_wait_ms(8.3);
        telemetry.record_touch_to_sim_ms(20.0);
        telemetry.record_render_cpu_ms(1.5);
        telemetry.record_render_acquire_ms(0.5);
        let start = 1_000_000_000u128;
        assert!(
            !telemetry.log_if_due(start, 0),
            "first call only opens the window"
        );
        assert!(
            !telemetry.log_if_due(start + 1_000_000_000, 0),
            "inside the window"
        );
        assert!(
            telemetry.log_if_due(start + LOG_INTERVAL_NS, 3),
            "two seconds after the window opened"
        );
        let summary = telemetry.summary();
        assert_eq!(summary.frames, 0, "the window restarted");
        assert_eq!(summary.skipped_frames, 0);
        assert_eq!(summary.hud_under_uploads, 0);
        assert_eq!(summary.touch_to_sim.samples, 0);
        assert_eq!(summary.render_cpu.samples, 0);
    }

    #[test]
    fn skipped_frames_ignore_zero_and_accumulate() {
        let telemetry = Telemetry::new();
        telemetry.record_skipped_frames(0);
        assert_eq!(telemetry.summary().skipped_frames, 0);
        telemetry.record_skipped_frames(3);
        telemetry.record_skipped_frames(1);
        assert_eq!(telemetry.summary().skipped_frames, 4);
    }

    #[test]
    fn json_exposes_every_phase_zero_counter() {
        let telemetry = Telemetry::new();
        telemetry.record_frame();
        telemetry.record_render_cpu_ms(2.0);
        let value: serde_json::Value = serde_json::from_str(&telemetry.json()).unwrap();
        for key in [
            "frames",
            "skipped_frames",
            "hud_under_uploads",
            "touch_due_wait",
            "touch_to_sim",
            "render_cpu",
            "render_acquire",
        ] {
            assert!(value.get(key).is_some(), "missing {key}");
        }
        assert!(value["render_cpu"]["samples"].as_u64().unwrap() >= 1);
        assert!(value["render_cpu"]["max_ms"].as_f64().unwrap() >= 2.0);
    }
}
