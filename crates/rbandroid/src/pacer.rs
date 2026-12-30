//! 只控制显示工作量，不改变音频、逻辑步长或触摸时间。

use std::sync::atomic::{AtomicU64, AtomicU8, Ordering::Relaxed};

static MODE: AtomicU8 = AtomicU8::new(0);
static STATS: AtomicU64 = AtomicU64::new(0);

pub(crate) fn set_mode(value: i32) {
    MODE.store(
        match value {
            1 => 1,
            2 => 2,
            _ => 0,
        },
        Relaxed,
    );
}

pub(crate) fn stats() -> i64 {
    STATS.load(Relaxed) as i64
}

#[derive(Default)]
pub(crate) struct Pacer {
    level: u8,
    pressure: u8,
    stable_since: Option<u128>,
    relief: bool,
    skipped_last: bool,
    skips: u64,
}

impl Pacer {
    pub(crate) fn reset(&mut self) {
        *self = Self::default();
        STATS.store(0, Relaxed);
    }

    pub(crate) fn begin(&mut self, vsync: u128, now: u128, period: u128) -> Option<u8> {
        let result = self.decide(MODE.load(Relaxed), vsync, now, period);
        STATS.store((self.skips << 8) | u64::from(self.level), Relaxed);
        result
    }

    fn decide(&mut self, mode: u8, vsync: u128, now: u128, period: u128) -> Option<u8> {
        let late = now.saturating_sub(vsync) > period / 2;
        if late {
            self.overload();
        }
        match mode {
            1 => self.level = 0,
            2 => self.level = 3,
            _ => {}
        }
        // 不能因每次回调都迟到而无限黑屏。即便过载也至少每两个回调出一帧。
        let skip = !self.skipped_last && (late || self.relief || self.level == 3);
        self.relief = false;
        self.skipped_last = skip;
        if skip {
            self.skips += 1;
            None
        } else {
            Some(self.level)
        }
    }

    fn overload(&mut self) {
        self.stable_since = None;
        self.pressure += 1;
        if self.pressure == 4 {
            self.pressure = 0;
            self.level = (self.level + 1).min(3);
        }
    }

    pub(crate) fn finish(&mut self, now: u128, period: u128, wall: u128, acquire: u128) {
        self.relief = acquire * 5 > period * 3 || wall > period;
        if self.relief {
            self.overload();
        } else if wall * 5 < period * 3 {
            self.pressure = self.pressure.saturating_sub(1);
            let start = *self.stable_since.get_or_insert(now);
            if now.saturating_sub(start) >= 3_000_000_000 {
                self.level = self.level.saturating_sub(1);
                self.stable_since = None;
            }
        } else {
            self.stable_since = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const P: u128 = 8_333_333;

    #[test]
    fn overload_drops_work_without_starving_display_and_recovers_gradually() {
        let mut pacer = Pacer::default();
        let mut now = 0;
        for level in 1..=3 {
            for _ in 0..4 {
                if pacer.decide(0, now, now, P).is_none() {
                    now += P;
                    assert!(pacer.decide(0, now, now, P).is_some());
                }
                pacer.finish(now, P, P * 2, 0);
                now += P;
            }
            assert_eq!(pacer.level, level);
        }
        assert_eq!(pacer.skips, 11);
        for target in (0..3).rev() {
            pacer.finish(now, P, P / 3, 0);
            pacer.finish(now + 2_999_999_999, P, P / 3, 0);
            assert_eq!(pacer.level, target + 1);
            now += 3_000_000_000;
            pacer.finish(now, P, P / 3, 0);
            assert_eq!(pacer.level, target);
        }
    }

    #[test]
    fn deadlines_backpressure_and_mode_overrides() {
        let mut pacer = Pacer::default();
        for i in 0..80 {
            let tick = i * P;
            assert_eq!(
                pacer.decide(1, tick, tick + P, P),
                (i % 2 == 1).then_some(0)
            );
        }
        pacer.finish(81 * P, P, P, P * 2 / 3);
        assert_eq!(pacer.decide(1, 82 * P, 82 * P, P), None);
        assert_eq!(pacer.decide(2, 83 * P, 83 * P, P), Some(3));
        assert_eq!(pacer.decide(2, 84 * P, 84 * P, P), None);
        assert_eq!(pacer.decide(1, 85 * P, 85 * P, P), Some(0));
    }
}
