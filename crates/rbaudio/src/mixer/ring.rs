//! 控制端到音频回调的有界无锁实时命令环（多生产者 / 单消费者）。
//!
//! 环只承载**实时命令**（现场击打、长按起停、即时释放）：长谱预排走排程计划
//! （[`super::Plan`]），因此环始终很小、始终给现场按键留位置。每个槽位用一个序号区分
//! 「空 / 已被生产者占用但还没写完 / 可读 / 已被消费者读走」，整条队列不需要 `unsafe`。
//!
//! 两侧都不等待：控制端 `try_push` 满则立刻返回 `false`（调用方记账，不阻塞 UI 线程）；
//! 回调 `pop` 遇到「生产者刚抢位还没写完」的槽位也立刻返回 `None`，把这条命令留到下一块。

use std::sync::atomic::{AtomicU64, Ordering};

/// 每条命令固定 4 个 64 位字，回调侧因此可以零分配地解码。
const COMMAND_WORDS: usize = 4;

/// 命令种类占 word0 的低 8 位。
pub(crate) const KIND_ONE_SHOT: u64 = 0;
pub(crate) const KIND_LOOP_START: u64 = 1;
pub(crate) const KIND_LOOP_RELEASE: u64 = 2;
pub(crate) const KIND_RELEASE_ALL_LOOPS: u64 = 3;

/// 一条混音命令。字段全部是数值，回调内不需要任何分配或析构。
///
/// 同一结构既用于实时命令环，也用于只读排程计划（[`super::Plan`]）——排程计划按
/// [`Command::frame`] 稳定排序后由回调按游标消费。
#[derive(Clone, Copy, Debug)]
pub(crate) struct Command {
    words: [u64; COMMAND_WORDS],
}

impl Command {
    /// 一次性音效：在 `start_frame` 起播放 `frames` 个样本帧。
    pub(crate) fn one_shot(slot: u32, frames: u32, start_frame: u64, gain: f32) -> Self {
        Self::voice(KIND_ONE_SHOT, slot, frames, start_frame, gain, 0)
    }

    /// 带键循环音效（长按）：`key` 是调用方字符串键折叠出的 64 位数值键。
    pub(crate) fn loop_start(
        slot: u32,
        frames: u32,
        start_frame: u64,
        gain: f32,
        key: u64,
    ) -> Self {
        Self::voice(KIND_LOOP_START, slot, frames, start_frame, gain, key)
    }

    fn voice(kind: u64, slot: u32, frames: u32, start_frame: u64, gain: f32, key: u64) -> Self {
        Self {
            words: [
                kind | (u64::from(slot) << 8),
                start_frame,
                u64::from(gain.to_bits()) | (u64::from(frames) << 32),
                key,
            ],
        }
    }

    /// 标记某个键的循环音效在本轮迭代结束后退休。
    pub(crate) fn release_loop(key: u64, frame: u64) -> Self {
        Self {
            words: [KIND_LOOP_RELEASE, frame, 0, key],
        }
    }

    /// 一次性丢弃所有键循环音效（会话结束/重来），一次性音效保留。
    pub(crate) fn release_all_loops() -> Self {
        Self {
            words: [KIND_RELEASE_ALL_LOOPS, 0, 0, 0],
        }
    }

    pub(crate) fn kind(&self) -> u64 {
        self.words[0] & 0xff
    }

    pub(crate) fn slot(&self) -> u32 {
        (self.words[0] >> 8) as u32
    }

    pub(crate) fn frame(&self) -> u64 {
        self.words[1]
    }

    pub(crate) fn gain(&self) -> f32 {
        f32::from_bits(self.words[2] as u32)
    }

    pub(crate) fn frames(&self) -> u32 {
        (self.words[2] >> 32) as u32
    }

    pub(crate) fn key(&self) -> u64 {
        self.words[3]
    }

    /// 是否是键控循环的起始命令（排程计划去重时需要区分）。
    pub(crate) fn is_loop_start(&self) -> bool {
        self.kind() == KIND_LOOP_START
    }
}

struct Slot {
    sequence: AtomicU64,
    words: [AtomicU64; COMMAND_WORDS],
}

pub(crate) struct CommandRing {
    buffer: Box<[Slot]>,
    mask: usize,
    /// 下一个生产位置（控制端推进）。
    head: AtomicU64,
    /// 下一个消费位置（回调独占推进）。
    tail: AtomicU64,
}

impl CommandRing {
    /// 容量必须是 2 的幂；构造时一次性分配，之后不再分配。
    pub(crate) fn new(capacity: usize) -> Self {
        assert!(
            capacity.is_power_of_two(),
            "命令环容量必须是 2 的幂：{capacity}"
        );
        let buffer = (0..capacity)
            .map(|index| Slot {
                sequence: AtomicU64::new(index as u64),
                words: [
                    AtomicU64::new(0),
                    AtomicU64::new(0),
                    AtomicU64::new(0),
                    AtomicU64::new(0),
                ],
            })
            .collect::<Vec<_>>()
            .into_boxed_slice();
        Self {
            buffer,
            mask: capacity - 1,
            head: AtomicU64::new(0),
            tail: AtomicU64::new(0),
        }
    }

    /// 下一个将被占用的位置。控制端用它作为「清空截断」水位：此位置之前的命令全部作废。
    pub(crate) fn next_position(&self) -> u64 {
        self.head.load(Ordering::Acquire)
    }

    /// 生产一条命令，返回它占用的位置；队列满返回 `None`（调用方立刻返回，不等待）。
    pub(crate) fn try_push(&self, command: &Command) -> Option<u64> {
        let mut position = self.head.load(Ordering::Relaxed);
        loop {
            let slot = &self.buffer[(position as usize) & self.mask];
            let sequence = slot.sequence.load(Ordering::Acquire);
            // wrapping_sub 并转成有符号数：负值表示槽位还没被消费者腾出来（队列满）。
            let difference = sequence.wrapping_sub(position) as i64;
            if difference == 0 {
                match self.head.compare_exchange_weak(
                    position,
                    position.wrapping_add(1),
                    Ordering::Relaxed,
                    Ordering::Relaxed,
                ) {
                    Ok(_) => {
                        for (word, value) in slot.words.iter().zip(command.words.iter()) {
                            word.store(*value, Ordering::Relaxed);
                        }
                        slot.sequence
                            .store(position.wrapping_add(1), Ordering::Release);
                        return Some(position);
                    }
                    Err(actual) => position = actual,
                }
            } else if difference < 0 {
                return None;
            } else {
                // 其他生产者已经占用了这个位置，重新读取生产位置。
                position = self.head.load(Ordering::Relaxed);
            }
        }
    }

    /// 回调独占消费：返回命令及其位置；队列为空、或者队首槽位还被生产者写着，返回 `None`。
    ///
    /// 不分配、不取锁、不自旋等待：撞上「正在写」就把这条命令留到下一块，单块成本有界。
    pub(crate) fn pop(&self) -> Option<(u64, Command)> {
        let position = self.tail.load(Ordering::Relaxed);
        let slot = &self.buffer[(position as usize) & self.mask];
        let expected = position.wrapping_add(1);
        if slot.sequence.load(Ordering::Acquire) != expected {
            return None;
        }
        let mut words = [0u64; COMMAND_WORDS];
        for (value, word) in words.iter_mut().zip(slot.words.iter()) {
            *value = word.load(Ordering::Relaxed);
        }
        slot.sequence.store(
            position.wrapping_add(self.buffer.len() as u64),
            Ordering::Release,
        );
        self.tail.store(position.wrapping_add(1), Ordering::Relaxed);
        Some((position, Command { words }))
    }

    #[cfg(test)]
    pub(crate) fn capacity(&self) -> usize {
        self.buffer.len()
    }
}
