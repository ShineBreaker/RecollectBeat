//! 只控制显示工作量，不改变音频、逻辑步长或触摸时间。
//!
//! 跳帧与降档只看**实测渲染工作量**（`finish` 记下的整帧耗时与等待纹理时间），不看回调
//! 迟不迟到。VSync 回调本身就可能稳定地晚到：线程调度抖动、系统合成器以 FIFO 方式交付帧时
//! 拿到的是上一帧的时间戳，这些都会让「本次回调比 VSync 晚了半个周期」长期为真，而实际渲染
//! 工作量可能只有 1 ms。按迟到跳帧会变成每两帧丢一次显示刷新——在高刷屏上就是 30 Hz 锁帧，
//! 与真正的过载无法区分。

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

    /// 这一帧要不要画、用哪一档画质；`None` 表示跳过这一帧。
    ///
    /// 只依据 `finish` 攒下的实测工作量，不读时钟：调用点是把渲染线程自己的迟到与否交给
    /// `finish` 去衡量（它记的 wall 里已经含了等待纹理的时间）。
    pub(crate) fn begin(&mut self) -> Option<u8> {
        let result = self.decide(MODE.load(Relaxed));
        STATS.store((self.skips << 8) | u64::from(self.level), Relaxed);
        result
    }

    fn decide(&mut self, mode: u8) -> Option<u8> {
        match mode {
            1 => self.level = 0,
            2 => self.level = 3,
            _ => {}
        }
        // 不能因每一帧都过载而无限黑屏。即便过载也至少每两个回调出一帧。
        let skip = !self.skipped_last && (self.relief || self.level == 3);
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
                if pacer.decide(0).is_none() {
                    now += P;
                    assert!(pacer.decide(0).is_some());
                }
                // 整帧耗时超过一个显示周期：这才是真正的过载。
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

    /// 轻抖动（线程晚醒、FIFO 拿到旧的 VSync 时间戳）但工作量很省：一帧都不该跳。
    ///
    /// 这是「高刷屏每两帧跳一次、看起来锁 30 Hz」的误杀来源：只要渲染实际只花了不到一个
    /// 周期，画面就该照常出。
    #[test]
    fn cheap_work_never_skips_however_often_it_is_called() {
        let mut pacer = Pacer::default();
        let period = 8_333_333u128;
        let mut now = 0;
        for _ in 0..600 {
            // 20 s 的 120 Hz 输出：每帧实测只花 1 ms，等待纹理 0。
            assert_eq!(pacer.decide(0), Some(0), "工作量够小就不该跳帧");
            pacer.finish(now, period, 1_000_000, 0);
            now += period;
        }
        assert_eq!(pacer.skips, 0);
        assert_eq!(pacer.level, 0, "没有实测过载就不该降档");
        // 60 Hz 的周期、同样的轻工作量也一样。
        let mut pacer = Pacer::default();
        for _ in 0..300 {
            assert_eq!(pacer.decide(0), Some(0));
            pacer.finish(now, 16_666_667, 1_000_000, 0);
            now += 16_666_667;
        }
        assert_eq!(pacer.skips, 0);
        assert_eq!(pacer.level, 0);
    }

    /// 真正的卡顿（等纹理超过 3/5 周期，或整帧耗时超过一个周期）才跳帧，且不连续跳两帧。
    #[test]
    fn stalled_texture_acquisition_drops_one_frame_but_keeps_presenting() {
        let mut pacer = Pacer::default();
        let period = 8_333_333u128;
        let mut now = 0;
        // 等待纹理 6 ms（超过 3/5 周期）：`finish` 记为过载，下一次 `begin` 跳一帧。
        assert_eq!(pacer.decide(0), Some(0));
        pacer.finish(now, period, 0, 6_000_000);
        assert_eq!(pacer.decide(0), None, "实测过载后跳一帧");
        assert_eq!(pacer.decide(0), Some(0), "绝不连续跳两帧");
        // 恢复正常耗时后不再跳。
        pacer.finish(now, period, 1_000_000, 0);
        for _ in 0..10 {
            assert_eq!(pacer.decide(0), Some(0));
            pacer.finish(now, period, 1_000_000, 0);
            now += period;
        }
    }

    #[test]
    fn deadlines_backpressure_and_mode_overrides() {
        let mut pacer = Pacer::default();
        // 极简模式锁最低档；没有实测过载就一帧都不跳。
        for _ in 0..80 {
            assert_eq!(pacer.decide(1), Some(0));
        }
        // 等纹理超过 3/5 周期算实测过载：下一次极简也不出帧。
        pacer.finish(81 * P, P, P, P * 2 / 3);
        assert_eq!(pacer.decide(1), None);
        // 始终极简模式（mode 2）锁最高档并每隔一帧跳一次。
        assert_eq!(pacer.decide(2), Some(3));
        assert_eq!(pacer.decide(2), None);
        assert_eq!(pacer.decide(1), Some(0));
    }
}
