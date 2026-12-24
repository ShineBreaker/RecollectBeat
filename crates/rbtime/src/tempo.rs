//! Tempo mapping between chart time and real playback time.

/// Monotonic, C1-smooth mapping between chart time and real playback time.
///
/// For `chart_time <= 0`, playback runs at `initial`.
/// Over `[0, duration_s]`, rate varies linearly from `initial` to `final_rate`.
/// For `chart_time >= duration_s`, playback stays at `final_rate`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TempoMap {
    initial: f64,
    final_rate: f64,
    duration_s: f64,
}

fn clamp_rate(rate: f64) -> f64 {
    if rate.is_nan() {
        1.0
    } else {
        rate.clamp(0.25, 4.0)
    }
}

fn clamp_duration(duration_s: f64) -> f64 {
    if duration_s.is_finite() {
        duration_s.max(1e-3)
    } else {
        1e-3
    }
}

impl TempoMap {
    pub const fn identity() -> Self {
        Self {
            initial: 1.0,
            final_rate: 1.0,
            duration_s: 1.0,
        }
    }

    pub fn constant(rate: f64) -> Self {
        let rate = clamp_rate(rate);
        Self {
            initial: rate,
            final_rate: rate,
            duration_s: 1.0,
        }
    }

    pub fn linear_ramp(initial: f64, final_rate: f64, duration_s: f64) -> Self {
        Self {
            initial: clamp_rate(initial),
            final_rate: clamp_rate(final_rate),
            duration_s: clamp_duration(duration_s),
        }
    }

    pub fn is_identity(self) -> bool {
        (self.initial - 1.0).abs() < 1e-9 && (self.final_rate - 1.0).abs() < 1e-9
    }

    pub fn is_constant(self) -> bool {
        (self.initial - self.final_rate).abs() < 1e-12
    }

    pub fn initial_rate(self) -> f64 {
        self.initial
    }

    pub fn final_rate(self) -> f64 {
        self.final_rate
    }

    pub fn duration_s(self) -> f64 {
        self.duration_s
    }

    pub fn rate_at_chart(self, chart_s: f64) -> f64 {
        let p = (chart_s / self.duration_s).clamp(0.0, 1.0);
        self.initial + (self.final_rate - self.initial) * p
    }

    /// Real time at `chart_s`, anchored at `real(0.0) = 0.0`.
    pub fn real_at_chart(self, chart_s: f64) -> f64 {
        if self.is_constant() || chart_s <= 0.0 {
            return chart_s / self.initial;
        }
        let k = (self.final_rate - self.initial) / self.duration_s;
        if chart_s <= self.duration_s {
            (k * chart_s / self.initial).ln_1p() / k
        } else {
            let ramp_real = (self.final_rate / self.initial).ln() / k;
            ramp_real + (chart_s - self.duration_s) / self.final_rate
        }
    }

    /// Chart time at real time `real_s`; exact closed-form inverse of [`Self::real_at_chart`].
    pub fn chart_at_real(self, real_s: f64) -> f64 {
        if self.is_constant() || real_s <= 0.0 {
            return real_s * self.initial;
        }
        let k = (self.final_rate - self.initial) / self.duration_s;
        let ramp_real = (self.final_rate / self.initial).ln() / k;
        if real_s <= ramp_real {
            (self.initial / k) * (k * real_s).exp_m1()
        } else {
            self.duration_s + (real_s - ramp_real) * self.final_rate
        }
    }

    /// Real elapsed time from `start_chart_s` to `chart_s`.
    pub fn real_time_from(self, start_chart_s: f64, chart_s: f64) -> f64 {
        self.real_at_chart(chart_s) - self.real_at_chart(start_chart_s)
    }

    /// Chart time reached after `real_elapsed_s` real seconds since `start_chart_s`.
    pub fn chart_at_real_from(self, start_chart_s: f64, real_elapsed_s: f64) -> f64 {
        self.chart_at_real(self.real_at_chart(start_chart_s) + real_elapsed_s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_roundtrip(tempo: TempoMap) {
        for step in -60..=240 {
            let chart_s = step as f64 * 0.05;
            let real_s = tempo.real_at_chart(chart_s);
            let back = tempo.chart_at_real(real_s);
            assert!(
                (back - chart_s).abs() < 1e-9,
                "roundtrip failed for {tempo:?} at chart_s={chart_s}: real={real_s} back={back}"
            );
        }
        assert!(tempo.real_at_chart(0.0).abs() < 1e-12);
        assert!(tempo.chart_at_real(0.0).abs() < 1e-12);
    }

    #[test]
    fn identity_is_exact_and_preserves_stream_origin_semantics() {
        let tempo = TempoMap::identity();
        assert!(tempo.is_identity());
        assert!(tempo.is_constant());
        for &t in &[-5.0, -1.0, -0.25, 0.0, 0.5, 1.0, 42.0] {
            assert_eq!(tempo.real_at_chart(t), t);
            assert_eq!(tempo.chart_at_real(t), t);
        }
        let lead = 2.0;
        let stream_s = 3.0;
        let user_offset = 0.03;
        assert!(
            (tempo.chart_at_real_from(-lead, stream_s - user_offset)
                - (stream_s - lead - user_offset))
                .abs()
                < 1e-12
        );
        assert_eq!(tempo.real_time_from(-lead, 0.0), lead);
        assert_eq!(tempo.chart_at_real_from(-lead, lead), 0.0);
    }

    #[test]
    fn constant_rates_map_linearly_and_roundtrip() {
        for rate in [0.75, 1.5, 0.5, 2.0] {
            let tempo = TempoMap::constant(rate);
            assert!(tempo.is_constant());
            assert_eq!(tempo.is_identity(), (rate - 1.0).abs() < 1e-9);
            assert_eq!(tempo.initial_rate(), rate);
            assert_eq!(tempo.final_rate(), rate);
            for &chart_s in &[-3.0, -0.5, 0.0, 0.25, 1.0, 7.0] {
                assert!((tempo.rate_at_chart(chart_s) - rate).abs() < 1e-12);
                assert!((tempo.real_at_chart(chart_s) - chart_s / rate).abs() < 1e-12);
                assert!((tempo.chart_at_real(chart_s) - chart_s * rate).abs() < 1e-12);
            }
            assert_roundtrip(tempo);
        }
    }

    #[test]
    fn wind_up_ramps_then_holds_final_rate() {
        let tempo = TempoMap::linear_ramp(1.0, 1.5, 2.0);
        assert!(!tempo.is_identity());
        assert!(!tempo.is_constant());
        assert_eq!(tempo.initial_rate(), 1.0);
        assert_eq!(tempo.final_rate(), 1.5);
        assert_eq!(tempo.duration_s(), 2.0);

        assert!((tempo.rate_at_chart(-1.0) - 1.0).abs() < 1e-12);
        assert!((tempo.rate_at_chart(0.0) - 1.0).abs() < 1e-12);
        assert!((tempo.rate_at_chart(1.0) - 1.25).abs() < 1e-12);
        assert!((tempo.rate_at_chart(2.0) - 1.5).abs() < 1e-12);
        assert!((tempo.rate_at_chart(10.0) - 1.5).abs() < 1e-12);

        // Negative lead-in still uses the initial rate.
        assert!((tempo.real_at_chart(-0.5) - -0.5).abs() < 1e-12);
        // Past-end tail continues at the final rate.
        let at_duration = tempo.real_at_chart(2.0);
        assert!((at_duration - 1.5_f64.ln() / 0.25).abs() < 1e-12);
        assert!((tempo.real_at_chart(3.0) - (at_duration + 1.0 / 1.5)).abs() < 1e-12);
        assert!((tempo.chart_at_real(at_duration + 1.0 / 1.5) - 3.0).abs() < 1e-12);
        assert_roundtrip(tempo);
    }

    #[test]
    fn wind_down_ramps_and_roundtrips_past_end_and_lead_in() {
        let tempo = TempoMap::linear_ramp(1.0, 0.75, 1.0);
        assert!(!tempo.is_identity());
        assert!(!tempo.is_constant());
        assert!((tempo.rate_at_chart(0.0) - 1.0).abs() < 1e-12);
        assert!((tempo.rate_at_chart(0.5) - 0.875).abs() < 1e-12);
        assert!((tempo.rate_at_chart(1.0) - 0.75).abs() < 1e-12);
        assert!((tempo.rate_at_chart(4.0) - 0.75).abs() < 1e-12);

        assert!((tempo.real_at_chart(-2.0) - -2.0).abs() < 1e-12);
        let at_duration = tempo.real_at_chart(1.0);
        assert!((at_duration - (0.75_f64.ln() / -0.25)).abs() < 1e-12);
        assert!((tempo.real_at_chart(2.5) - (at_duration + 1.5 / 0.75)).abs() < 1e-12);
        assert!((tempo.chart_at_real(at_duration + 1.5 / 0.75) - 2.5).abs() < 1e-12);
        assert_roundtrip(tempo);
    }

    #[test]
    fn ramps_are_strictly_monotonic_in_both_directions() {
        for tempo in [
            TempoMap::linear_ramp(1.0, 1.5, 2.0),
            TempoMap::linear_ramp(1.0, 0.75, 2.0),
            TempoMap::linear_ramp(2.0, 0.5, 0.5),
            TempoMap::constant(0.75),
            TempoMap::constant(2.0),
        ] {
            let mut previous_real = f64::NEG_INFINITY;
            let mut previous_chart = f64::NEG_INFINITY;
            for step in -200..=400 {
                let chart_s = step as f64 * 0.02;
                let real_s = tempo.real_at_chart(chart_s);
                assert!(
                    real_s > previous_real,
                    "non-monotonic real_at_chart for {tempo:?} at {chart_s}: {real_s} <= {previous_real}"
                );
                previous_real = real_s;

                let chart_back = tempo.chart_at_real(real_s);
                assert!(
                    chart_back > previous_chart,
                    "non-monotonic chart_at_real for {tempo:?} at {real_s}: {chart_back} <= {previous_chart}"
                );
                previous_chart = chart_back;
            }
        }
    }

    #[test]
    fn negative_lead_in_and_stream_origin_helpers_match() {
        for tempo in [
            TempoMap::constant(0.75),
            TempoMap::constant(1.5),
            TempoMap::linear_ramp(1.0, 1.5, 1.0),
            TempoMap::linear_ramp(1.0, 0.75, 0.3),
            TempoMap::linear_ramp(1.5, 0.5, 0.7),
        ] {
            let lead_s = 2.0;
            assert!((tempo.real_at_chart(-lead_s) - -lead_s / tempo.initial_rate()).abs() < 1e-12);
            assert!((tempo.chart_at_real(tempo.real_at_chart(-lead_s)) - -lead_s).abs() < 1e-12);
            assert!((tempo.real_time_from(-lead_s, -lead_s)).abs() < 1e-12);
            assert!(
                (tempo.real_time_from(-lead_s, 0.0) - lead_s / tempo.initial_rate()).abs() < 1e-12
            );
            for &chart_s in &[-2.0, -1.0, 0.0, 0.4, 1.0, 3.5] {
                let real_elapsed = tempo.real_time_from(-lead_s, chart_s);
                let back = tempo.chart_at_real_from(-lead_s, real_elapsed);
                assert!(
                    (back - chart_s).abs() < 1e-9,
                    "stream helper roundtrip failed for {tempo:?} at {chart_s}: {back}"
                );
            }
        }
    }

    #[test]
    fn constructors_clamp_untrusted_rates_and_durations() {
        assert_eq!(TempoMap::constant(0.01).initial_rate(), 0.25);
        assert_eq!(TempoMap::constant(100.0).initial_rate(), 4.0);
        assert_eq!(TempoMap::constant(f64::NAN).initial_rate(), 1.0);
        assert_eq!(TempoMap::constant(f64::INFINITY).initial_rate(), 4.0);

        let ramp = TempoMap::linear_ramp(0.01, 99.0, 0.0);
        assert_eq!(ramp.initial_rate(), 0.25);
        assert_eq!(ramp.final_rate(), 4.0);
        assert_eq!(ramp.duration_s(), 1e-3);
        let ramp_nan = TempoMap::linear_ramp(1.0, 1.5, f64::NAN);
        assert!(ramp_nan.duration_s().is_finite());
        assert!(ramp_nan.real_at_chart(0.01).is_finite());
        assert!(ramp_nan.chart_at_real(0.01).is_finite());
    }
}
