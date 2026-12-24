//! Clock-domain mapping for the RecollectBeat runtime.
//!
//! Audio is the authoritative clock: the audio layer reports *anchors* — "frame N of the output
//! stream reaches the DAC at monotonic instant T" — and this crate turns any monotonic instant
//! (a frame callback, a touch's hardware timestamp) into chart time. Between anchors the model
//! coasts on the monotonic clock; the anchor stream is smoothed with an exponential moving
//! average so a single late or jittery timestamp does not move the chart, and a stream restart
//! (frame counter going backwards) rebases instead of jumping backwards.
//!
//! Nothing here reads a device or the wall clock: every value is passed in, so the model is
//! unit-tested with synthetic anchors. The only platform code is [`SystemMonotonic`], which
//! reads `CLOCK_MONOTONIC` — the same time base as AAudio timestamps and NDK input events.

pub mod tempo;

pub use tempo::TempoMap;

use std::time::Duration;

/// Nanosecond precision monotonic instant, in the system `CLOCK_MONOTONIC` time base.
pub type MonotonicNs = u128;

/// An anchor from the audio output: `audio_frames` is the stream position (frames since the
/// stream started, lead silence included) that reaches the DAC at `monotonic_ns`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Anchor {
    pub monotonic_ns: MonotonicNs,
    pub audio_frames: u64,
}

/// Source of "now" for the runtime; injectable for tests.
pub trait MonotonicClock: Send + Sync {
    fn now_ns(&self) -> MonotonicNs;
}

/// `clock_gettime(CLOCK_MONOTONIC)`.
#[derive(Debug, Default, Clone, Copy)]
pub struct SystemMonotonic;

#[cfg(unix)]
impl MonotonicClock for SystemMonotonic {
    fn now_ns(&self) -> MonotonicNs {
        let mut ts = libc::timespec {
            tv_sec: 0,
            tv_nsec: 0,
        };
        // SAFETY: `ts` is a valid, writable timespec; the call has no other preconditions.
        let rc = unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut ts) };
        debug_assert_eq!(
            rc, 0,
            "clock_gettime(CLOCK_MONOTONIC) never fails on Linux/Android"
        );
        ts.tv_sec as u128 * 1_000_000_000 + ts.tv_nsec as u128
    }
}

/// Smoothing parameters.
#[derive(Debug, Clone, Copy)]
pub struct Smoothing {
    /// Weight of the newest anchor's offset (0..=1). Smaller is smoother.
    pub offset_alpha: f64,
    /// Weight of the newest anchor's implied rate (0..=1).
    pub rate_alpha: f64,
    /// Anchors whose implied rate falls outside this band are treated as noise and ignored.
    pub max_rate_error: f64,
}

impl Default for Smoothing {
    fn default() -> Self {
        Smoothing {
            offset_alpha: 0.1,
            rate_alpha: 0.05,
            max_rate_error: 0.01,
        }
    }
}

/// Audio-to-monotonic mapping for one play session.
#[derive(Debug, Clone)]
pub struct ClockModel {
    sample_rate: u32,
    lead_s: f64,
    /// Playback-speed mapping applied on top of the real audio clock.
    tempo: TempoMap,
    smoothing: Smoothing,
    /// Audio-time offset established by anchors: `audio_s = monotonic_s + offset_s`.
    offset_s: Option<f64>,
    /// User calibration: positive delays the chart relative to the audio clock (the player
    /// experiences notes arriving later); applied last in `chart_time`. This is a manual
    /// compensation knob, NOT a measured device latency — device latency enters through the
    /// anchors themselves.
    user_offset_s: f64,
    /// Frames per monotonic second implied by recent anchors; ~1.0 * sample_rate.
    rate: f64,
    last: Option<Anchor>,
}

impl ClockModel {
    /// `lead_s` seconds of silence precede the chart in the stream, so chart time is negative
    /// until the song starts.
    pub fn new(sample_rate: u32, lead_s: f64) -> ClockModel {
        ClockModel {
            sample_rate: sample_rate.max(1),
            lead_s,
            tempo: TempoMap::identity(),
            smoothing: Smoothing::default(),
            offset_s: None,
            user_offset_s: 0.0,
            rate: f64::from(sample_rate.max(1)),
            last: None,
        }
    }

    pub fn with_smoothing(mut self, smoothing: Smoothing) -> ClockModel {
        self.smoothing = smoothing;
        self
    }

    pub fn with_tempo(mut self, tempo: TempoMap) -> ClockModel {
        self.tempo = tempo;
        self
    }

    pub fn set_tempo(&mut self, tempo: TempoMap) {
        self.tempo = tempo;
    }

    pub fn tempo(&self) -> TempoMap {
        self.tempo
    }

    pub fn lead_s(&self) -> f64 {
        self.lead_s
    }

    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    /// Feed the newest anchor. The first anchor sets the mapping outright; later ones are
    /// smoothed. An anchor whose frame position went backwards (stream restarted) rebases.
    pub fn anchor(&mut self, anchor: Anchor) {
        let anchor_offset = anchor.audio_frames as f64 / f64::from(self.sample_rate)
            - (anchor.monotonic_ns as f64) * 1e-9;
        match self.last {
            None => {
                self.offset_s = Some(anchor_offset);
            }
            Some(previous) => {
                if anchor.audio_frames < previous.audio_frames {
                    log::info!(
                        "clock: stream restarted (frames {} <- {}), rebasing",
                        anchor.audio_frames,
                        previous.audio_frames
                    );
                    self.offset_s = Some(anchor_offset);
                    self.rate = f64::from(self.sample_rate);
                } else {
                    let dt =
                        (anchor.monotonic_ns.saturating_sub(previous.monotonic_ns)) as f64 * 1e-9;
                    if dt > 0.0 {
                        let implied_rate =
                            (anchor.audio_frames - previous.audio_frames) as f64 / dt;
                        let nominal = f64::from(self.sample_rate);
                        if (implied_rate / nominal - 1.0).abs() <= self.smoothing.max_rate_error {
                            self.rate += (implied_rate - self.rate) * self.smoothing.rate_alpha;
                        } else {
                            log::debug!("clock: ignoring anchor with implied rate {implied_rate:.1} (nominal {nominal})");
                        }
                    }
                    if let Some(offset) = self.offset_s {
                        self.offset_s =
                            Some(offset + (anchor_offset - offset) * self.smoothing.offset_alpha);
                    } else {
                        self.offset_s = Some(anchor_offset);
                    }
                }
            }
        }
        self.last = Some(anchor);
    }

    /// Chart time at a monotonic instant, or `None` before the first anchor.
    ///
    /// Between anchors the model extrapolates with the smoothed rate, so a touch timestamp that
    /// is slightly older than the newest anchor still maps consistently.
    pub fn chart_time(&self, monotonic_ns: MonotonicNs) -> Option<f64> {
        let offset = self.offset_s?;
        let mono_s = monotonic_ns as f64 * 1e-9;
        let since = self.last.map_or(0.0, |last| {
            (monotonic_ns.saturating_sub(last.monotonic_ns)) as f64 * 1e-9
        });
        let audio_s = mono_s + offset + since * (self.rate / f64::from(self.sample_rate) - 1.0);
        if self.tempo.is_identity() {
            Some(audio_s - self.lead_s - self.user_offset_s)
        } else {
            Some(
                self.tempo
                    .chart_at_real_from(-self.lead_s, audio_s - self.user_offset_s),
            )
        }
    }

    /// Stream time (including lead-in) at which `chart_s` is reached, relative to the
    /// stream origin.
    pub fn stream_time_for_chart(&self, chart_s: f64) -> f64 {
        if self.tempo.is_identity() {
            chart_s + self.lead_s + self.user_offset_s
        } else {
            self.tempo.real_time_from(-self.lead_s, chart_s) + self.user_offset_s
        }
    }

    /// User calibration offset in seconds; see the field docs for the sign convention.
    pub fn set_user_offset_s(&mut self, offset_s: f64) {
        self.user_offset_s = offset_s;
    }

    pub fn user_offset_s(&self) -> f64 {
        self.user_offset_s
    }

    /// Forget every anchor (a stopped session); the next anchor starts fresh.
    pub fn reset(&mut self) {
        self.offset_s = None;
        self.rate = f64::from(self.sample_rate);
        self.last = None;
    }
}

/// Convenience for callers that have a clock: chart time "now".
pub fn chart_time_now(model: &ClockModel, clock: &dyn MonotonicClock) -> Option<f64> {
    model.chart_time(clock.now_ns())
}

/// Seconds <-> nanoseconds helpers kept here so callers share one rounding.
pub fn duration_to_ns(d: Duration) -> MonotonicNs {
    d.as_nanos()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    #[derive(Default)]
    struct FakeClock(AtomicU64);

    impl FakeClock {
        fn advance_s(&self, s: f64) {
            self.0.fetch_add((s * 1e9) as u64, Ordering::SeqCst);
        }
    }

    impl MonotonicClock for FakeClock {
        fn now_ns(&self) -> MonotonicNs {
            u128::from(self.0.load(Ordering::SeqCst))
        }
    }

    const SR: u32 = 48_000;

    fn anchor(monotonic_s: f64, frames: u64) -> Anchor {
        Anchor {
            monotonic_ns: (monotonic_s * 1e9) as u128,
            audio_frames: frames,
        }
    }

    #[test]
    fn chart_time_is_negative_during_the_lead_in() {
        let mut model = ClockModel::new(SR, 2.0);
        assert_eq!(model.chart_time(0), None, "no anchor yet");
        model.anchor(anchor(10.0, 0));
        assert_eq!(model.chart_time(10_000_000_000), Some(-2.0));
        assert_eq!(model.chart_time(12_000_000_000), Some(0.0));
        assert!((model.chart_time(12_500_000_000).unwrap() - 0.5).abs() < 1e-9);
    }

    #[test]
    fn steady_anchors_keep_the_mapping_and_jitter_is_smoothed() {
        let mut model = ClockModel::new(SR, 0.0).with_smoothing(Smoothing {
            offset_alpha: 0.5,
            rate_alpha: 0.5,
            max_rate_error: 0.01,
        });
        // Anchors every 10 ms with the frame count tracking exactly.
        model.anchor(anchor(0.0, 0));
        for i in 1..=10 {
            let t = i as f64 * 0.01;
            model.anchor(anchor(t, (t * SR as f64) as u64));
        }
        assert!((model.chart_time(100_000_000).unwrap() - 0.1).abs() < 1e-6);

        // One anchor reporting a position 100 ms ahead (a bogus timestamp) moves the chart
        // by only half of that, and the next correct anchor pulls it back.
        model.anchor(anchor(0.11, (0.21 * SR as f64) as u64));
        let bumped = model.chart_time(110_000_000).unwrap();
        assert!(
            bumped > 0.1 + 0.04 && bumped < 0.1 + 0.06,
            "bumped={bumped}"
        );
        model.anchor(anchor(0.12, (0.12 * SR as f64) as u64));
        let back = model.chart_time(120_000_000).unwrap();
        assert!(back > 0.1 && back < 0.16, "back={back}");
    }

    #[test]
    fn anchors_with_an_absurd_rate_are_ignored_for_the_rate_estimate() {
        let mut model = ClockModel::new(SR, 0.0);
        model.anchor(anchor(0.0, 0));
        // 10 ms of monotonic time but 1 s of frames: not a plausible rate, offset still smooths.
        model.anchor(anchor(0.01, SR as u64));
        assert!((model.rate - SR as f64).abs() < 1.0, "rate stays nominal");
    }

    #[test]
    fn a_restarted_stream_rebases_instead_of_running_backwards() {
        let mut model = ClockModel::new(SR, 0.0);
        model.anchor(anchor(0.0, 0));
        model.anchor(anchor(1.0, SR as u64));
        assert!((model.chart_time(1_000_000_000).unwrap() - 1.0).abs() < 1e-6);
        // The stream restarts: frame 0 again, but 5 s later on the monotonic clock.
        model.anchor(anchor(5.0, 0));
        assert_eq!(model.chart_time(5_000_000_000), Some(0.0));
        assert!((model.rate - SR as f64).abs() < 1e-9);
    }

    #[test]
    fn between_anchors_the_model_coasts_at_the_nominal_rate() {
        let mut model = ClockModel::new(SR, 1.0);
        model.anchor(anchor(0.0, SR as u64));
        assert_eq!(model.chart_time(0), Some(0.0));
        assert!((model.chart_time(250_000_000).unwrap() - 0.25).abs() < 1e-9);
        assert!((model.chart_time(100_000_000).unwrap() - 0.10).abs() < 1e-9);
    }

    #[test]
    fn reset_forgets_the_mapping() {
        let mut model = ClockModel::new(SR, 0.0);
        model.anchor(anchor(0.0, 0));
        assert!(model.chart_time(0).is_some());
        model.reset();
        assert!(model.chart_time(0).is_none());
    }

    #[test]
    fn chart_time_now_reads_the_injected_clock() {
        let clock = FakeClock::default();
        let mut model = ClockModel::new(SR, 0.0);
        model.anchor(anchor(0.0, 0));
        clock.advance_s(0.5);
        assert!((chart_time_now(&model, &clock).unwrap() - 0.5).abs() < 1e-9);
    }

    #[cfg(unix)]
    #[test]
    fn system_monotonic_advances() {
        let clock = SystemMonotonic;
        let a = clock.now_ns();
        std::thread::sleep(Duration::from_millis(2));
        let b = clock.now_ns();
        assert!(b > a);
        assert!(b - a < 1_000_000_000, "monotonic must not jump");
    }
    #[test]
    fn user_offset_delays_chart_time() {
        let clock = FakeClock::default();
        let mut model = ClockModel::new(48_000, 2.0);
        model.anchor(Anchor {
            monotonic_ns: clock.now_ns(),
            audio_frames: 0,
        });
        model.set_user_offset_s(0.030);
        clock.advance_s(3.0);
        let t = model.chart_time(clock.now_ns()).expect("chart time");
        // 3 s of audio, minus 2 s lead-in, minus 30 ms user delay.
        assert!((t - 0.97).abs() < 1e-6, "t={t}");
    }
    #[test]
    fn clock_model_tempo_accessors_default_to_identity() {
        let mut model = ClockModel::new(SR, 0.5);
        assert_eq!(model.tempo(), TempoMap::identity());

        let ramp = TempoMap::linear_ramp(1.0, 1.5, 2.0);
        model.set_tempo(ramp);
        assert_eq!(model.tempo(), ramp);

        let model = model.with_tempo(TempoMap::constant(1.5));
        assert_eq!(model.tempo(), TempoMap::constant(1.5));
    }

    #[test]
    fn clock_model_half_time_maps_stream_time_through_the_tempo_map() {
        let mut model = ClockModel::new(SR, 1.0).with_tempo(TempoMap::constant(0.75));
        model.anchor(anchor(0.0, 0));

        let at_start = model.chart_time(0).expect("chart time");
        assert!((at_start - -1.0).abs() < 1e-9, "at_start={at_start}");

        let zero_stream_s = model.stream_time_for_chart(0.0);
        assert!((zero_stream_s - 1.0 / 0.75).abs() < 1e-12);
        let mapped_zero = model
            .chart_time((zero_stream_s * 1e9) as u128)
            .expect("chart time");
        assert!(mapped_zero.abs() < 1e-6, "mapped_zero={mapped_zero}");

        let half_stream_s = model.stream_time_for_chart(0.5);
        assert!((half_stream_s - 1.5 / 0.75).abs() < 1e-12);
        let mapped_half = model
            .chart_time((half_stream_s * 1e9) as u128)
            .expect("chart time");
        assert!(
            (mapped_half - 0.5).abs() < 1e-6,
            "mapped_half={mapped_half}"
        );

        // One real second after chart zero advances half-time by 0.75 chart seconds.
        let progressed = model
            .chart_time(((zero_stream_s + 1.0) * 1e9) as u128)
            .expect("chart time");
        assert!((progressed - 0.75).abs() < 1e-6, "progressed={progressed}");
    }

    #[test]
    fn clock_model_double_time_with_user_offset_roundtrips_stream_time() {
        let tempo = TempoMap::constant(1.5);
        let lead_s = 2.0;
        let user_offset_s = 0.04;
        let mut model = ClockModel::new(SR, lead_s).with_tempo(tempo);
        model.set_user_offset_s(user_offset_s);
        model.anchor(anchor(0.0, 0));

        for &chart_s in &[-2.0, -0.5, 0.0, 0.25, 1.0, 4.0] {
            let stream_s = model.stream_time_for_chart(chart_s);
            let expected = tempo.real_time_from(-lead_s, chart_s) + user_offset_s;
            assert!((stream_s - expected).abs() < 1e-12);
            let mapped = model
                .chart_time((stream_s * 1e9) as u128)
                .expect("chart time");
            assert!(
                (mapped - chart_s).abs() < 1e-6,
                "chart_s={chart_s} mapped={mapped}"
            );
        }
    }

    #[test]
    fn clock_model_wind_up_and_wind_down_roundtrip_stream_time() {
        let lead_s = 1.5;
        let user_offset_s = 0.02;
        for tempo in [
            TempoMap::linear_ramp(1.0, 1.5, 1.0),
            TempoMap::linear_ramp(1.0, 0.75, 1.5),
        ] {
            let mut model = ClockModel::new(SR, lead_s).with_tempo(tempo);
            model.set_user_offset_s(user_offset_s);
            model.anchor(anchor(0.0, 0));

            for &chart_s in &[-lead_s, -0.5, 0.0, 0.5, 1.0, 2.0, 4.0] {
                let stream_s = model.stream_time_for_chart(chart_s);
                let expected = tempo.real_time_from(-lead_s, chart_s) + user_offset_s;
                assert!(stream_s >= 0.0);
                assert!((stream_s - expected).abs() < 1e-12);
                let mapped = model
                    .chart_time((stream_s * 1e9) as u128)
                    .expect("chart time");
                assert!(
                    (mapped - chart_s).abs() < 1e-6,
                    "tempo={tempo:?} chart_s={chart_s} mapped={mapped}"
                );
            }

            let mut last = f64::NEG_INFINITY;
            for step in 0..80 {
                let monotonic_ns = ((step as f64 * 0.05) * 1e9) as u128;
                let chart_s = model.chart_time(monotonic_ns).expect("chart time");
                assert!(chart_s > last, "tempo={tempo:?} step={step}");
                last = chart_s;
            }
        }
    }

    #[test]
    fn clock_model_identity_keeps_stream_time_for_chart_unchanged() {
        let mut model = ClockModel::new(SR, 2.0);
        model.anchor(anchor(0.0, 0));
        model.set_user_offset_s(0.03);

        for &chart_s in &[-2.0, -0.5, 0.0, 1.0, 5.0] {
            let stream_s = model.stream_time_for_chart(chart_s);
            assert!((stream_s - (chart_s + 2.0 + 0.03)).abs() < 1e-12);
            let mapped = model
                .chart_time((stream_s * 1e9) as u128)
                .expect("chart time");
            assert!((mapped - chart_s).abs() < 1e-6);
        }
    }
}
