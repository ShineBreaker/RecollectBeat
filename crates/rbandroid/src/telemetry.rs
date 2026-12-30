//! Low-overhead play-path telemetry: the Phase 0 feedback loop for hit latency and stutter.
//!
//! Every recorder is a relaxed atomic update over fixed-size storage — no allocation, no lock
//! and no log call on the hot path. The render thread calls [`Telemetry::log_if_due`] once per
//! display tick; every [`LOG_INTERVAL_NS`] it prints one summary line and starts a new window.
//! The same numbers are exposed as JSON for the debug dump via [`Telemetry::value`].
//!
//! Latency semantics the counters measure (all host-tested). The distinction that matters is
//! between what is really observed on the play path and what is only inferred:
//! - `frames`: successful presentations of a `Playing` session — a renderer call that returned
//!   success while a play session was stepping. Menu, card and studio refreshes, failed surface
//!   acquisitions and non-playing session frames are not frames.
//! - `sim_catchup_steps`: logic steps the cursor jumped over inside one `advance` without a
//!   presented frame of their own. These are *catch-up steps*, not dropped display frames: the
//!   cursor skipped them because the render thread woke late, not because the compositor
//!   dropped an already-rendered frame.
//! - `touch_due_wait`: how long a pointer event waits for the logic step that owns it, i.e.
//!   `time_at_frame(due_frame) - event.time_s`. This is the 60 Hz sampling floor, not a
//!   measured delay: `due_frame` rounds up while `Playback::advance_to` rounds down.
//! - `touch_to_queue`: `CLOCK_MONOTONIC` from the hardware event timestamp to the render thread
//!   draining the event out of the input queue (`Session::push_touch`).
//! - `touch_to_step`: `CLOCK_MONOTONIC` from the hardware event timestamp to the `advance` call
//!   whose step actually consumed the event. It is read from the monotonic clock at that
//!   moment, never from the (possibly stale) vsync timestamp the frame was driven with. The
//!   difference between the two is what the render thread itself added.
//! - `render_wall`: wall-clock time of the whole `Renderer::render` call. It includes the wait
//!   for the surface texture (`render_acquire`), i.e. it is not CPU time.
//! - `render_acquire`: the part of `render_wall` spent in `get_current_texture`.
//! - `hud_under_uploads`: behind-notes HUD images Compose uploaded during a `Playing` session
//!   and the renderer accepted; studio/menu refreshes and rejected or presenter-less uploads are
//!   not counted.
//! - `audio_xrun_callbacks`: output-stream error callbacks the audio callback counted for the
//!   current stream. It is a callback count, not a hardware XRun total.
//!
//! Percentiles are approximated from the histogram buckets and the exact maximum, so `p50`/`p99`
//! are reported as the *upper bound of the bucket* that holds the rank: buckets are 1 ms wide
//! below 16 ms (error < 1 ms, enough to tell 5 ms from 3 ms) and double above it (error up to
//! the bucket width, e.g. a 120 ms sample lands in `[64, 128) ms`). The `max` is exact, so a
//! stall is always visible exactly even where the percentile is coarse.

use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};

/// Log target of the summary line; `android_logger` prints it under the `RecollectBeat` tag.
pub const LOG_TARGET: &str = "rbtelemetry";
/// Interval between two summary lines, in `CLOCK_MONOTONIC` nanoseconds.
pub const LOG_INTERVAL_NS: u128 = 2_000_000_000;
/// Buckets `0..LINEAR_BUCKETS` cover `[k, k+1)` ms; the rest double from `LOG_BASE_US`.
const LINEAR_BUCKETS: usize = 16;
const LOG_BASE_US: u64 = 16_000;
/// 16 ms-bins plus 16 doubling buckets reach ~17 minutes.
const BUCKETS: usize = 32;
/// Sentinel for "no summary line printed yet"; 0 is a valid `CLOCK_MONOTONIC` value.
const NO_LOG_YET: u64 = u64::MAX;

/// Bucket holding `us` microseconds.
fn bucket_of(us: u64) -> usize {
    let ms = us / 1_000;
    if ms < LINEAR_BUCKETS as u64 {
        return ms as usize;
    }
    let doubling = 64 - (us / LOG_BASE_US).leading_zeros() as usize;
    (LINEAR_BUCKETS + doubling - 1).min(BUCKETS - 1)
}

/// Inclusive upper bound of one bucket in microseconds, used to report percentiles.
fn bucket_upper_us(index: usize) -> u64 {
    if index < LINEAR_BUCKETS {
        (index as u64 + 1) * 1_000
    } else {
        LOG_BASE_US.saturating_mul(1 << (index - LINEAR_BUCKETS + 1))
    }
}

/// Fixed-size atomic latency histogram with exact count, minimum, sum and maximum.
pub struct Histogram {
    buckets: [AtomicU32; BUCKETS],
    count: AtomicU64,
    sum_us: AtomicU64,
    min_us: AtomicU64,
    max_us: AtomicU64,
}

/// Read-only view of one histogram. `p50_ms` / `p99_ms` are bucket upper bounds (see the module
/// documentation for the bucket layout); the other fields are exact.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct HistogramSummary {
    pub samples: u64,
    pub min_ms: f64,
    pub avg_ms: f64,
    pub p50_ms: f64,
    pub p99_ms: f64,
    pub max_ms: f64,
}

impl HistogramSummary {
    /// Compact `n=.. min=.. avg=.. p50<=.. p99<=.. max=..` text for the logcat line; `<=` marks
    /// the percentile as a bucket upper bound.
    pub fn text(&self) -> String {
        if self.samples == 0 {
            return "n=0".to_owned();
        }
        format!(
            "n={} min={:.1}ms avg={:.1}ms p50<={:.0}ms p99<={:.0}ms max={:.1}ms",
            self.samples, self.min_ms, self.avg_ms, self.p50_ms, self.p99_ms, self.max_ms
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
            min_us: AtomicU64::new(u64::MAX),
            max_us: AtomicU64::new(0),
        }
    }

    /// Record one sample in microseconds.
    pub fn record_us(&self, us: u64) {
        self.buckets[bucket_of(us)].fetch_add(1, Ordering::Relaxed);
        self.count.fetch_add(1, Ordering::Relaxed);
        self.sum_us.fetch_add(us, Ordering::Relaxed);
        self.min_us.fetch_min(us, Ordering::Relaxed);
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
            min_ms: self.min_us.load(Ordering::Relaxed) as f64 / 1000.0,
            avg_ms: self.sum_us.load(Ordering::Relaxed) as f64 / samples as f64 / 1000.0,
            p50_ms: self.percentile_ms(samples, 0.50),
            p99_ms: self.percentile_ms(samples, 0.99),
            max_ms: self.max_us.load(Ordering::Relaxed) as f64 / 1000.0,
        }
    }

    /// Upper bound of the bucket holding the `p` quantile (`p` in `0..=1`).
    fn percentile_ms(&self, samples: u64, p: f64) -> f64 {
        let rank = ((p * samples as f64).ceil() as u64).clamp(1, samples);
        let mut seen = 0u64;
        for (index, bucket) in self.buckets.iter().enumerate() {
            seen += u64::from(bucket.load(Ordering::Relaxed));
            if seen >= rank {
                return bucket_upper_us(index) as f64 / 1000.0;
            }
        }
        // A concurrent record can leave the per-bucket sum behind the count; the exact maximum
        // is always a safe upper bound.
        self.max_us.load(Ordering::Relaxed) as f64 / 1000.0
    }

    /// Clear the window; called only by the single render thread that logs it.
    fn reset(&self) {
        for bucket in &self.buckets {
            bucket.store(0, Ordering::Relaxed);
        }
        self.count.store(0, Ordering::Relaxed);
        self.sum_us.store(0, Ordering::Relaxed);
        self.min_us.store(u64::MAX, Ordering::Relaxed);
        self.max_us.store(0, Ordering::Relaxed);
    }
}

/// All play-path counters and histograms. [`TELEMETRY`] is the process-wide instance; a
/// [`crate::session::Session`] may point at another instance so tests stay isolated.
pub struct Telemetry {
    frames: AtomicU64,
    sim_catchup_steps: AtomicU64,
    hud_under_uploads: AtomicU64,
    /// Latest observed cumulative callback count of the current output stream.
    audio_xrun_callbacks: AtomicU64,
    touch_due_wait: Histogram,
    touch_to_queue: Histogram,
    touch_to_step: Histogram,
    render_wall: Histogram,
    render_acquire: Histogram,
    /// `CLOCK_MONOTONIC` nanoseconds of the last summary line.
    last_log_ns: AtomicU64,
}

/// Read-only view of the counters, used by the debug dump and the log line.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct TelemetrySummary {
    pub frames: u64,
    pub sim_catchup_steps: u64,
    pub hud_under_uploads: u64,
    pub audio_xrun_callbacks: u64,
    pub touch_due_wait: HistogramSummary,
    pub touch_to_queue: HistogramSummary,
    pub touch_to_step: HistogramSummary,
    pub render_wall: HistogramSummary,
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
            sim_catchup_steps: AtomicU64::new(0),
            hud_under_uploads: AtomicU64::new(0),
            audio_xrun_callbacks: AtomicU64::new(0),
            touch_due_wait: Histogram::new(),
            touch_to_queue: Histogram::new(),
            touch_to_step: Histogram::new(),
            render_wall: Histogram::new(),
            render_acquire: Histogram::new(),
            last_log_ns: AtomicU64::new(NO_LOG_YET),
        }
    }

    pub fn record_frame(&self) {
        self.frames.fetch_add(1, Ordering::Relaxed);
    }

    pub fn record_sim_catchup_steps(&self, steps: u64) {
        if steps > 0 {
            self.sim_catchup_steps.fetch_add(steps, Ordering::Relaxed);
        }
    }

    pub fn record_hud_under_upload(&self) {
        self.hud_under_uploads.fetch_add(1, Ordering::Relaxed);
    }

    pub fn record_touch_due_wait_ms(&self, ms: f64) {
        self.touch_due_wait.record_ms(ms);
    }

    pub fn record_touch_to_queue_ms(&self, ms: f64) {
        self.touch_to_queue.record_ms(ms);
    }

    pub fn record_touch_to_step_ms(&self, ms: f64) {
        self.touch_to_step.record_ms(ms);
    }

    pub fn record_render_wall_ms(&self, ms: f64) {
        self.render_wall.record_ms(ms);
    }

    pub fn record_render_acquire_ms(&self, ms: f64) {
        self.render_acquire.record_ms(ms);
    }

    pub fn summary(&self) -> TelemetrySummary {
        TelemetrySummary {
            frames: self.frames.load(Ordering::Relaxed),
            sim_catchup_steps: self.sim_catchup_steps.load(Ordering::Relaxed),
            hud_under_uploads: self.hud_under_uploads.load(Ordering::Relaxed),
            audio_xrun_callbacks: self.audio_xrun_callbacks.load(Ordering::Relaxed),
            touch_due_wait: self.touch_due_wait.summary(),
            touch_to_queue: self.touch_to_queue.summary(),
            touch_to_step: self.touch_to_step.summary(),
            render_wall: self.render_wall.summary(),
            render_acquire: self.render_acquire.summary(),
        }
    }

    /// JSON snapshot for `Command::DebugDump`; callers embed the value directly.
    pub fn value(&self) -> serde_json::Value {
        let summary = self.summary();
        serde_json::json!({
            "frames": summary.frames,
            "sim_catchup_steps": summary.sim_catchup_steps,
            "hud_under_uploads": summary.hud_under_uploads,
            "audio_xrun_callbacks": summary.audio_xrun_callbacks,
            "touch_due_wait": histogram_json(&summary.touch_due_wait),
            "touch_to_queue": histogram_json(&summary.touch_to_queue),
            "touch_to_step": histogram_json(&summary.touch_to_step),
            "render_wall": histogram_json(&summary.render_wall),
            "render_acquire": histogram_json(&summary.render_acquire),
        })
    }

    /// Print the window summary when `now_ns` is at least [`LOG_INTERVAL_NS`] past the last one,
    /// then start a new window. `audio_xrun_callbacks` is the sink's cumulative callback count;
    /// it is surfaced to the debug dump on every call and never reset with the window. The
    /// first call only opens the window. Returns whether a line was printed.
    pub fn log_if_due(&self, now_ns: u128, audio_xrun_callbacks: u64) -> bool {
        self.audio_xrun_callbacks
            .store(audio_xrun_callbacks, Ordering::Relaxed);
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
        log::info!(
            target: LOG_TARGET,
            "frames={} catchup_steps={} hud_under_uploads={} audio_xrun_callbacks={} \
             touch_due_wait {} | touch_to_queue {} | touch_to_step {} | render_wall {} | \
             render_acquire {} (p50/p99 = bucket upper bound)",
            summary.frames,
            summary.sim_catchup_steps,
            summary.hud_under_uploads,
            summary.audio_xrun_callbacks,
            summary.touch_due_wait.text(),
            summary.touch_to_queue.text(),
            summary.touch_to_step.text(),
            summary.render_wall.text(),
            summary.render_acquire.text(),
        );
        self.frames.store(0, Ordering::Relaxed);
        self.sim_catchup_steps.store(0, Ordering::Relaxed);
        self.hud_under_uploads.store(0, Ordering::Relaxed);
        self.touch_due_wait.reset();
        self.touch_to_queue.reset();
        self.touch_to_step.reset();
        self.render_wall.reset();
        self.render_acquire.reset();
        true
    }
}

/// The process-wide instance used by the render thread and the session.
pub static TELEMETRY: Telemetry = Telemetry::new();

fn histogram_json(value: &HistogramSummary) -> serde_json::Value {
    serde_json::json!({
        "samples": value.samples,
        "min_ms": value.min_ms,
        "avg_ms": value.avg_ms,
        "p50_ms": value.p50_ms,
        "p99_ms": value.p99_ms,
        "max_ms": value.max_ms,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn histogram_reports_count_range_average_and_quantiles() {
        let histogram = Histogram::new();
        assert_eq!(histogram.summary(), HistogramSummary::default());
        assert_eq!(histogram.summary().text(), "n=0");
        histogram.record_ms(2.0);
        histogram.record_ms(4.0);
        let summary = histogram.summary();
        assert_eq!(summary.samples, 2);
        assert!((summary.min_ms - 2.0).abs() < 1e-9);
        assert!((summary.max_ms - 4.0).abs() < 1e-9);
        assert!((summary.avg_ms - 3.0).abs() < 1e-9);
        // Bucket upper bounds: 2 ms sits in [2, 3), 4 ms in [4, 5).
        assert!((summary.p50_ms - 3.0).abs() < 1e-9);
        assert!((summary.p99_ms - 5.0).abs() < 1e-9);
        assert_eq!(
            summary.text(),
            "n=2 min=2.0ms avg=3.0ms p50<=3ms p99<=5ms max=4.0ms"
        );
        // Non-finite and negative samples clamp to zero instead of poisoning the sum.
        histogram.record_ms(f64::NAN);
        histogram.record_ms(-1.0);
        let summary = histogram.summary();
        assert_eq!(summary.samples, 4);
        assert!((summary.min_ms - 0.0).abs() < 1e-9);
        assert!((summary.avg_ms - 1.5).abs() < 1e-9);
    }

    #[test]
    fn buckets_resolve_five_milliseconds_below_the_doubling_range() {
        // 1 ms buckets below 16 ms: a 3 ms body and a 5 ms body never share a bucket.
        let slow = Histogram::new();
        let fast = Histogram::new();
        for _ in 0..98 {
            fast.record_ms(3.0);
            slow.record_ms(3.0);
        }
        fast.record_ms(3.0);
        slow.record_ms(5.0);
        let fast = fast.summary();
        let slow = slow.summary();
        assert_eq!(fast.p99_ms, 4.0);
        assert_eq!(slow.p99_ms, 6.0);
        assert!(
            slow.p99_ms - fast.p99_ms >= 2.0,
            "5 ms stays distinguishable"
        );
        // Above 16 ms the buckets double; the percentile reports the bucket upper bound while
        // the maximum stays exact, so a stall is never rounded away.
        let stall = Histogram::new();
        stall.record_ms(120.0);
        let summary = stall.summary();
        assert_eq!(summary.p99_ms, 128.0);
        assert!((summary.max_ms - 120.0).abs() < 1e-9);
    }

    #[test]
    fn histogram_buckets_cover_every_sample_size_without_allocating() {
        let histogram = Histogram::new();
        for us in [0, 1, 999, 1_000, 16_667, 120_000, 10_000_000, u64::MAX / 2] {
            histogram.record_us(us);
        }
        let samples: u32 = histogram
            .buckets
            .iter()
            .map(|bucket| bucket.load(Ordering::Relaxed))
            .sum();
        assert_eq!(samples, 8, "every sample lands in exactly one bucket");
        assert_eq!(histogram.summary().samples, 8);
    }

    #[test]
    fn summary_line_waits_for_the_window_and_then_starts_a_new_one() {
        let telemetry = Telemetry::new();
        telemetry.record_frame();
        telemetry.record_sim_catchup_steps(2);
        telemetry.record_hud_under_upload();
        telemetry.record_touch_due_wait_ms(8.3);
        telemetry.record_touch_to_queue_ms(1.0);
        telemetry.record_touch_to_step_ms(20.0);
        telemetry.record_render_wall_ms(1.5);
        telemetry.record_render_acquire_ms(0.5);
        let start = 1_000_000_000u128;
        assert!(
            !telemetry.log_if_due(start, 0),
            "first call only opens the window"
        );
        assert_eq!(telemetry.summary().frames, 1, "opening keeps the window");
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
        assert_eq!(summary.sim_catchup_steps, 0);
        assert_eq!(summary.hud_under_uploads, 0);
        assert_eq!(summary.touch_to_queue.samples, 0);
        assert_eq!(summary.touch_to_step.samples, 0);
        assert_eq!(summary.render_wall.samples, 0);
        // The audio callback count is cumulative for the stream, not part of the window.
        assert_eq!(summary.audio_xrun_callbacks, 3);
    }

    #[test]
    fn sim_catchup_steps_ignore_zero_and_accumulate() {
        let telemetry = Telemetry::new();
        telemetry.record_sim_catchup_steps(0);
        assert_eq!(telemetry.summary().sim_catchup_steps, 0);
        telemetry.record_sim_catchup_steps(3);
        telemetry.record_sim_catchup_steps(1);
        assert_eq!(telemetry.summary().sim_catchup_steps, 4);
    }

    #[test]
    fn value_exposes_every_phase_zero_counter() {
        let telemetry = Telemetry::new();
        telemetry.record_frame();
        telemetry.record_render_wall_ms(2.0);
        telemetry.log_if_due(0, 7);
        let value = telemetry.value();
        for key in [
            "frames",
            "sim_catchup_steps",
            "hud_under_uploads",
            "audio_xrun_callbacks",
            "touch_due_wait",
            "touch_to_queue",
            "touch_to_step",
            "render_wall",
            "render_acquire",
        ] {
            assert!(value.get(key).is_some(), "missing {key}");
        }
        assert_eq!(value["audio_xrun_callbacks"], 7);
        assert!(value["render_wall"]["samples"].as_u64().unwrap() >= 1);
        assert!(value["render_wall"]["max_ms"].as_f64().unwrap() >= 2.0);
        for key in ["render_wall", "touch_to_step"] {
            for field in ["samples", "min_ms", "avg_ms", "p50_ms", "p99_ms", "max_ms"] {
                assert!(value[key].get(field).is_some(), "missing {key}.{field}");
            }
        }
    }
}
