//! 无锁音频锚点单元：音频回调作为唯一写者发布完整快照，任意线程读者取一致副本。
//!
//! 这是 Seqlock（序号锁）而不是互斥锁：写者（实时回调）只做原子存储与内存屏障，
//! 永不阻塞、永不分配；读者若恰好撞上写入中会重试，但不会阻塞写者。
//! 序号 0 表示尚未发布过锚点，此后每次发布加 2，奇数值表示写入进行中。
//!
//! 锚点算法（首帧 DAC 投影、下一回调投影、累计提交帧数、回调到 DAC 延迟）只在这里实现一次，
//! cpal 与 Android AAudio 两个输出后端共用；后端只负责给出本回调首帧的 DAC 时刻与当前时刻。

use std::sync::atomic::{fence, AtomicU64, Ordering};

use super::StreamAnchor;

/// 一个 `StreamAnchor` 拆成的 u64 字数（两个 u128 各拆两个字 + 4 个标量）。
const WORDS: usize = 8;

pub(super) struct AnchorCell {
    seq: AtomicU64,
    words: [AtomicU64; WORDS],
    /// 已累计提交的回调帧数（跨流重建延续）。
    frames_submitted: AtomicU64,
    /// 回调到 DAC 的预测延迟（帧）；`u64::MAX` 表示尚未测到。
    latency_frames: AtomicU64,
}

impl AnchorCell {
    pub(super) const fn new() -> Self {
        Self {
            seq: AtomicU64::new(0),
            words: [const { AtomicU64::new(0) }; WORDS],
            frames_submitted: AtomicU64::new(0),
            latency_frames: AtomicU64::new(u64::MAX),
        }
    }

    /// 发布一个输出回调块的锚点。只允许该流的音频回调线程调用，无锁、无分配。
    ///
    /// `playback_ns` 是本回调首帧到达 DAC 的投影时刻（`CLOCK_MONOTONIC` 纳秒），`now_ns` 是
    /// 本回调的当前时刻；两者之差按输出帧率折算成回调到 DAC 的延迟。`song_frames`、
    /// `generation`、`playing` 原样保留 transport 代次语义。
    #[allow(clippy::too_many_arguments)]
    pub(super) fn publish_block(
        &self,
        playback_ns: u128,
        now_ns: u128,
        frames: usize,
        rate: u32,
        channels: u16,
        song_frames: u64,
        generation: u64,
        playing: bool,
    ) {
        let rate = rate.max(1);
        let frame_ns = (frames as u128).saturating_mul(1_000_000_000) / u128::from(rate);
        let latency_ns = playback_ns.saturating_sub(now_ns);
        let latency_frames =
            u64::try_from(latency_ns.saturating_mul(u128::from(rate)) / 1_000_000_000)
                .unwrap_or(u64::MAX);
        let submitted = self
            .frames_submitted
            .fetch_add(frames as u64, Ordering::Relaxed)
            + frames as u64;
        self.publish(StreamAnchor {
            playback_ns,
            next_playback_ns: playback_ns.saturating_add(frame_ns),
            frames_submitted: submitted,
            song_frames,
            generation,
            playing,
            rate,
            channels,
        });
        self.latency_frames.store(latency_frames, Ordering::Release);
    }

    /// 读取最近一次完整发布的锚点；从未发布时返回 `None`。
    pub(super) fn anchor(&self) -> Option<StreamAnchor> {
        loop {
            let before = self.seq.load(Ordering::Acquire);
            if before & 1 != 0 {
                std::hint::spin_loop();
                continue;
            }
            if before == 0 {
                return None;
            }
            let mut words = [0u64; WORDS];
            for (slot, word) in self.words.iter().zip(words.iter_mut()) {
                *word = slot.load(Ordering::Relaxed);
            }
            fence(Ordering::Acquire);
            if self.seq.load(Ordering::Relaxed) != before {
                std::hint::spin_loop();
                continue;
            }
            let flags = words[7];
            return Some(StreamAnchor {
                playback_ns: join_u128(words[0], words[1]),
                next_playback_ns: join_u128(words[2], words[3]),
                frames_submitted: words[4],
                song_frames: words[5],
                generation: words[6],
                playing: flags & 1 != 0,
                rate: ((flags >> 1) & 0xFFFF_FFFF) as u32,
                channels: ((flags >> 33) & 0xFFFF) as u16,
            });
        }
    }

    /// 实测回调到 DAC 延迟（帧）；尚未测到为 `None`。
    pub(super) fn latency_frames(&self) -> Option<u64> {
        match self.latency_frames.load(Ordering::Acquire) {
            u64::MAX => None,
            frames => Some(frames),
        }
    }

    /// 新流的路由必须重新实测：旧流上的延迟观测不代表新流。
    pub(super) fn reset_latency(&self) {
        self.latency_frames.store(u64::MAX, Ordering::Release);
    }

    /// 快照发布：奇数序号标记写入中，偶数序号提交，读者据此重试。
    fn publish(&self, anchor: StreamAnchor) {
        let seq = self.seq.load(Ordering::Relaxed);
        self.seq.store(seq.wrapping_add(1), Ordering::Relaxed);
        fence(Ordering::Release);

        let [playback_lo, playback_hi] = split_u128(anchor.playback_ns);
        let [next_lo, next_hi] = split_u128(anchor.next_playback_ns);
        let flags = u64::from(anchor.playing)
            | (u64::from(anchor.rate) << 1)
            | (u64::from(anchor.channels) << 33);
        let values = [
            playback_lo,
            playback_hi,
            next_lo,
            next_hi,
            anchor.frames_submitted,
            anchor.song_frames,
            anchor.generation,
            flags,
        ];
        for (slot, value) in self.words.iter().zip(values) {
            slot.store(value, Ordering::Relaxed);
        }
        fence(Ordering::Release);
        self.seq.store(seq.wrapping_add(2), Ordering::Release);
    }
}

fn split_u128(value: u128) -> [u64; 2] {
    [value as u64, (value >> 64) as u64]
}

fn join_u128(lo: u64, hi: u64) -> u128 {
    (u128::from(hi) << 64) | u128::from(lo)
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::sync::Arc;
    use std::thread;

    use super::*;

    const RATE: u32 = 48_000;
    const CHANNELS: u16 = 2;
    const FRAMES: usize = 192;

    fn publish_sample(cell: &AnchorCell, sequence: u64) {
        let playback_ns = 1_000_000_000_u128 + u128::from(sequence) * 4_000_000;
        cell.publish_block(
            playback_ns,
            playback_ns.saturating_sub(4_000_000),
            FRAMES,
            RATE,
            CHANNELS,
            sequence * FRAMES as u64 / 2,
            sequence / 1000,
            sequence.is_multiple_of(2),
        );
    }

    /// 校验一条快照的字段彼此自洽：任何撕裂（比如新 playback_ns 配旧提交帧数）都会被抓到。
    fn assert_consistent(anchor: &StreamAnchor, previous_frames: &mut u64) -> u64 {
        assert!(anchor.frames_submitted >= *previous_frames);
        assert_eq!(anchor.frames_submitted % FRAMES as u64, 0);
        let sequence = anchor.frames_submitted / FRAMES as u64;
        assert_eq!(
            anchor.playback_ns,
            1_000_000_000_u128 + u128::from(sequence) * 4_000_000
        );
        assert_eq!(anchor.next_playback_ns - anchor.playback_ns, 4_000_000);
        assert_eq!(anchor.song_frames, sequence * FRAMES as u64 / 2);
        assert_eq!(anchor.generation, sequence / 1000);
        assert_eq!(anchor.playing, sequence.is_multiple_of(2));
        assert_eq!(anchor.rate, RATE);
        assert_eq!(anchor.channels, CHANNELS);
        *previous_frames = anchor.frames_submitted;
        sequence
    }

    #[test]
    fn empty_cell_reads_none_until_first_publish() {
        let cell = AnchorCell::new();
        assert_eq!(cell.anchor(), None);
        publish_sample(&cell, 1);
        let anchor = cell.anchor().unwrap();
        let mut previous = 0;
        assert_eq!(assert_consistent(&anchor, &mut previous), 1);
        assert_eq!(cell.latency_frames(), Some(FRAMES as u64));
    }

    #[test]
    fn reset_latency_forgets_the_previous_measurement() {
        let cell = AnchorCell::new();
        publish_sample(&cell, 1);
        assert!(cell.latency_frames().is_some());
        cell.reset_latency();
        assert_eq!(cell.latency_frames(), None);
        // 锚点本身仍然有效。
        assert!(cell.anchor().is_some());
    }

    /// 读者在写者高速发布时只会读到完整快照；写者用握手等所有读者都看到至少两次不同快照
    /// 才收尾，因此 `seen > 1` 与字段自洽性在任意调度（含 release 并行测试）下都确定成立。
    #[test]
    fn concurrent_readers_never_observe_torn_snapshots() {
        const READERS: usize = 3;
        /// 写者兜底上限：正常握手会在几百次内结束，这里防止读者异常时忙等。
        const MAX_SEQUENCE: u64 = 5_000_000;

        let cell = Arc::new(AnchorCell::new());
        let done = Arc::new(AtomicBool::new(false));
        let satisfied = Arc::new(AtomicUsize::new(0));
        let start = Arc::new(std::sync::Barrier::new(READERS + 1));

        let writer = {
            let cell = Arc::clone(&cell);
            let done = Arc::clone(&done);
            let satisfied = Arc::clone(&satisfied);
            let start = Arc::clone(&start);
            thread::spawn(move || {
                start.wait();
                let mut sequence = 1_u64;
                // 握手：每个读者观察到第二次更新的快照后才收尾。
                while satisfied.load(Ordering::Acquire) < READERS && sequence <= MAX_SEQUENCE {
                    publish_sample(&cell, sequence);
                    sequence += 1;
                }
                done.store(true, Ordering::Release);
            })
        };
        let mut readers = Vec::new();
        for _ in 0..READERS {
            let cell = Arc::clone(&cell);
            let done = Arc::clone(&done);
            let satisfied = Arc::clone(&satisfied);
            let start = Arc::clone(&start);
            readers.push(thread::spawn(move || {
                start.wait();
                let mut previous_frames = 0u64;
                let mut seen = 0u64;
                let mut first_sequence = None;
                let mut reported = false;
                while !done.load(Ordering::Acquire) || seen == 0 {
                    let Some(anchor) = cell.anchor() else {
                        continue;
                    };
                    seen += 1;
                    let sequence = assert_consistent(&anchor, &mut previous_frames);
                    if !reported {
                        match first_sequence {
                            None => first_sequence = Some(sequence),
                            Some(first) if sequence != first => {
                                // 每个读者只向写者汇报一次，避免单个读者抢先把握手计数填满。
                                reported = true;
                                satisfied.fetch_add(1, Ordering::AcqRel);
                            }
                            Some(_) => {}
                        }
                    }
                }
                assert!(seen > 1, "握手应保证读者至少看到两次不同的快照");
            }));
        }
        for reader in readers {
            reader.join().unwrap();
        }
        writer.join().unwrap();
    }
}
