//! 音频回调独占的混音状态：固定容量活动声部表、实时命令待定堆、排程计划游标与样本槽位图。
//!
//! 这里有两个待激活来源，职责分开：
//!
//! - **排程计划**（[`super::Plan`]，随场景一次发布的只读有序数组）：回调只维护一个游标，
//!   每块把到达本块的条目直接激活。长谱（上万条）因此不占任何队列容量，也不需要在回调里
//!   排序或分配。
//! - **实时命令**（现场击打、长按起停）：从有界实时环里取出，未来帧的进定长待定堆。
//!
//! 所有容器都在构造时一次分配好，之后只做定点赋值、交换与原地压缩，因此回调路径既不分配
//! 也不释放堆内存，也不持有任何锁。样本缓冲的 `Arc` 由控制线程持有，回调只记录槽位号，
//! 并用 `refs` 位图告诉控制线程「这个槽位还有人用」。

use std::sync::atomic::{AtomicU64, Ordering};

use super::ring::{
    Command, KIND_LOOP_RELEASE, KIND_LOOP_START, KIND_ONE_SHOT, KIND_RELEASE_ALL_LOOPS,
};
use super::Scene;

/// 活动声部表容量：满表时偷走最旧的一次性音效，循环音效永不被偷。
pub(crate) const MAX_SFX_VOICES: usize = 64;
/// 实时命令待定堆容量：刚好等于实时环容量——环里每条未消费的实时命令都放得下，长谱走
/// 排程计划，不占这里。
pub(crate) const PENDING_CAPACITY: usize = super::REALTIME_CAPACITY;
/// 样本槽数量：等于位图的位数（`MASK_WORDS * 64`）。
pub(crate) const SAMPLE_SLOTS: usize = 256;
/// `in_use` 位图的字数。
pub(crate) const MASK_WORDS: usize = SAMPLE_SLOTS / 64;

/// 一个混音声部。
#[derive(Clone, Copy)]
pub(crate) struct Voice {
    pub(super) slot: u32,
    pub(super) frames: u32,
    pub(super) start_frame: u64,
    pub(super) gain: f32,
    /// 循环键（0 表示一次性音效）。
    pub(super) key: u64,
    pub(super) is_loop: bool,
    pub(super) release_frame: Option<u64>,
    pub(super) release_after_loop: bool,
    pub(super) release_end_frame: Option<u64>,
}

const EMPTY_VOICE: Voice = Voice {
    slot: 0,
    frames: 0,
    start_frame: 0,
    gain: 0.0,
    key: 0,
    is_loop: false,
    release_frame: None,
    release_after_loop: false,
    release_end_frame: None,
};

/// 预排程堆的元素：声部加上插入序号，用于同帧的稳定排序。
#[derive(Clone, Copy)]
pub(super) struct PendingEntry {
    pub(super) voice: Voice,
    pub(super) sequence: u64,
}

const EMPTY_ENTRY: PendingEntry = PendingEntry {
    voice: EMPTY_VOICE,
    sequence: 0,
};

/// 固定容量最小堆：按 `(start_frame, sequence)` 排序，与旧的 `BinaryHeap` 语义一致。
pub(super) struct PendingHeap {
    entries: Vec<PendingEntry>,
    len: usize,
}

impl PendingHeap {
    pub(super) fn preallocated() -> Self {
        Self {
            entries: vec![EMPTY_ENTRY; PENDING_CAPACITY],
            len: 0,
        }
    }

    pub(super) fn is_full(&self) -> bool {
        self.len == self.entries.len()
    }

    pub(super) fn peek(&self) -> Option<&Voice> {
        (self.len > 0).then(|| &self.entries[0].voice)
    }

    /// 调用方保证 `!is_full()`。
    pub(super) fn push(&mut self, entry: PendingEntry) {
        let mut index = self.len;
        self.entries[index] = entry;
        self.len += 1;
        while index > 0 {
            let parent = (index - 1) / 2;
            if comes_before(&self.entries[parent], &self.entries[index]) {
                break;
            }
            self.entries.swap(parent, index);
            index = parent;
        }
    }

    pub(super) fn pop(&mut self) -> Option<PendingEntry> {
        if self.len == 0 {
            return None;
        }
        let top = self.entries[0];
        self.len -= 1;
        if self.len == 0 {
            return Some(top);
        }
        self.entries[0] = self.entries[self.len];
        let mut index = 0;
        loop {
            let left = index * 2 + 1;
            let right = left + 1;
            let mut smallest = index;
            if left < self.len && comes_before(&self.entries[left], &self.entries[smallest]) {
                smallest = left;
            }
            if right < self.len && comes_before(&self.entries[right], &self.entries[smallest]) {
                smallest = right;
            }
            if smallest == index {
                break;
            }
            self.entries.swap(index, smallest);
            index = smallest;
        }
        Some(top)
    }

    pub(super) fn iter_mut(&mut self) -> impl Iterator<Item = &mut Voice> {
        self.entries[..self.len]
            .iter_mut()
            .map(|entry| &mut entry.voice)
    }

    /// 是否已有同键循环音效在等待起播（含已标记释放的）。
    fn has_loop_key(&self, key: u64) -> bool {
        self.entries[..self.len]
            .iter()
            .any(|entry| entry.voice.is_loop && entry.voice.key == key)
    }
}

fn comes_before(left: &PendingEntry, right: &PendingEntry) -> bool {
    (left.voice.start_frame, left.sequence) < (right.voice.start_frame, right.sequence)
}

/// 固定容量活动声部表，保持插入顺序（「偷走最旧的一次性音效」依赖这个顺序）。
pub(super) struct VoiceTable {
    voices: Vec<Voice>,
    len: usize,
}

impl VoiceTable {
    pub(super) fn preallocated() -> Self {
        Self {
            voices: vec![EMPTY_VOICE; MAX_SFX_VOICES],
            len: 0,
        }
    }

    pub(super) fn is_full(&self) -> bool {
        self.len == MAX_SFX_VOICES
    }

    pub(super) fn push(&mut self, voice: Voice) {
        self.voices[self.len] = voice;
        self.len += 1;
    }

    /// 移除并返回指定位置的声部，后面的声部整体前移，保持插入顺序。
    pub(super) fn remove(&mut self, index: usize) -> Voice {
        let removed = self.voices[index];
        self.len -= 1;
        for cursor in index..self.len {
            self.voices[cursor] = self.voices[cursor + 1];
        }
        removed
    }

    /// 最旧的一次性音效位置（循环音效永不被偷）。
    pub(super) fn oldest_one_shot(&self) -> Option<usize> {
        self.voices[..self.len]
            .iter()
            .position(|voice| !voice.is_loop)
    }

    /// 是否已有同键且未被释放的循环音效（重按同一键不叠加）。
    fn has_active_loop(&self, key: u64) -> bool {
        self.voices[..self.len]
            .iter()
            .any(|voice| voice.is_loop && voice.key == key && !voice.release_after_loop)
    }
}

/// 回调独占状态。仅由持有 `Mixer::render` 单消费者声明的线程访问。
pub(crate) struct RenderState {
    /// 已观察到的清空代次（控制端 `clear_sfx` 自增）。
    pub(super) epoch: u64,
    /// 清空截断水位：位置小于它的命令一律丢弃。
    pub(super) cut: u64,
    /// 已应用到哪条命令（下一条待处理的位置），控制端据此回收样本槽。
    pub(super) processed: u64,
    /// 因待定堆已满而暂时无法应用的实时命令。
    pub(super) carry: Option<(u64, Command)>,
    active: VoiceTable,
    pending: PendingHeap,
    /// 已观察到的排程计划代次。
    plan_epoch: u64,
    /// 排程计划里第一个尚未激活的条目索引。
    plan_cursor: usize,
    /// 每个样本槽在回调中的声部引用计数。
    refs: [u16; SAMPLE_SLOTS],
    /// 由 `refs` 导出的占用位图。
    mask: [u64; MASK_WORDS],
    mask_dirty: [bool; MASK_WORDS],
    next_sequence: u64,
}

impl RenderState {
    pub(crate) fn new() -> Self {
        Self {
            epoch: 0,
            cut: 0,
            processed: 0,
            carry: None,
            active: VoiceTable::preallocated(),
            pending: PendingHeap::preallocated(),
            plan_epoch: 0,
            plan_cursor: 0,
            refs: [0; SAMPLE_SLOTS],
            mask: [0; MASK_WORDS],
            mask_dirty: [false; MASK_WORDS],
            next_sequence: 0,
        }
    }

    fn add_ref(&mut self, slot: u32) {
        let index = slot as usize;
        let count = &mut self.refs[index];
        *count = count.saturating_add(1);
        if *count == 1 {
            let word = index / 64;
            self.mask[word] |= 1u64 << (index % 64);
            self.mask_dirty[word] = true;
        }
    }

    fn release_ref(&mut self, slot: u32) {
        let index = slot as usize;
        let count = &mut self.refs[index];
        *count = count.saturating_sub(1);
        if *count == 0 {
            let word = index / 64;
            self.mask[word] &= !(1u64 << (index % 64));
            self.mask_dirty[word] = true;
        }
    }

    /// 把发生变化的位图字发布给控制线程。
    pub(crate) fn publish_mask(&mut self, target: &[AtomicU64; MASK_WORDS]) {
        for (index, word) in target.iter().enumerate() {
            if std::mem::take(&mut self.mask_dirty[index]) {
                word.store(self.mask[index], Ordering::Release);
            }
        }
    }

    /// 丢弃所有尚未结束的声部（清空/重来）并归还样本槽引用。
    pub(crate) fn drop_all_voices(&mut self) {
        for index in 0..self.active.len {
            let slot = self.active.voices[index].slot;
            self.release_ref(slot);
        }
        self.active.len = 0;
        for index in 0..self.pending.len {
            let slot = self.pending.entries[index].voice.slot;
            self.release_ref(slot);
        }
        self.pending.len = 0;
        // 未应用的命令不持有引用，直接丢弃即可。
        self.carry = None;
    }

    /// 应用一条实时命令。返回 `false` 表示待定堆已满，命令需要留在 carry 里等下一块。
    ///
    /// `block_start` 是本次渲染块的起始输出帧位置，用于判断「已到期的释放是否立即生效」。
    pub(super) fn apply(&mut self, command: &Command, block_start: u64) -> bool {
        match command.kind() {
            KIND_ONE_SHOT | KIND_LOOP_START => {
                let is_loop = command.kind() == KIND_LOOP_START;
                let key = command.key();
                if is_loop && (self.active.has_active_loop(key) || self.pending.has_loop_key(key)) {
                    // 重复按键：不叠加声部（调用方可以每帧无脑重报同一个键）。
                    return true;
                }
                if self.pending.is_full() {
                    return false;
                }
                let slot = command.slot();
                self.add_ref(slot);
                let sequence = self.next_sequence;
                self.next_sequence = self.next_sequence.wrapping_add(1);
                self.pending.push(PendingEntry {
                    voice: Voice {
                        slot,
                        frames: command.frames(),
                        start_frame: command.frame(),
                        gain: command.gain(),
                        key,
                        is_loop,
                        release_frame: None,
                        release_after_loop: false,
                        release_end_frame: None,
                    },
                    sequence,
                });
                true
            }
            KIND_LOOP_RELEASE => {
                self.release_keyed_loop(command.key(), command.frame(), block_start);
                true
            }
            KIND_RELEASE_ALL_LOOPS => {
                self.drop_keyed_voices();
                true
            }
            _ => true,
        }
    }

    /// 标记某个键的循环音效在本轮迭代结束后退休（`block_start` 用来判断是否立即生效）。
    fn release_keyed_loop(&mut self, key: u64, frame: u64, block_start: u64) {
        for voice in self.active.voices[..self.active.len].iter_mut() {
            if voice.is_loop && voice.key == key {
                voice.release_frame = Some(frame);
                if frame <= block_start {
                    voice.release_after_loop = true;
                }
            }
        }
        for voice in self.pending.iter_mut() {
            if voice.is_loop && voice.key == key {
                voice.release_frame = Some(frame);
                if frame <= block_start {
                    voice.release_after_loop = true;
                }
            }
        }
    }

    /// 一次性丢弃所有键控循环音效；一次性音效（打击音）继续响完。
    fn drop_keyed_voices(&mut self) {
        let mut keep = 0usize;
        for index in 0..self.active.len {
            let voice = self.active.voices[index];
            if voice.is_loop {
                self.release_ref(voice.slot);
            } else {
                if keep != index {
                    self.active.voices[keep] = voice;
                }
                keep += 1;
            }
        }
        self.active.len = keep;

        let mut cursor = 0usize;
        let mut pending_len = self.pending.len;
        while cursor < pending_len {
            let voice = self.pending.entries[cursor].voice;
            if voice.is_loop {
                self.release_ref(voice.slot);
                pending_len -= 1;
                if cursor != pending_len {
                    self.pending.entries[cursor] = self.pending.entries[pending_len];
                }
            } else {
                cursor += 1;
            }
        }
        // 删除会破坏堆序（堆里被换入的元素可能更小），重新建堆即可，代价只在
        // 「release_all_loops」这个每局一次的调用上。
        self.pending.len = pending_len;
        self.pending.rebuild();
    }

    /// 排程计划里一个到期的条目：与 [`Self::apply`] 同样的语义，但直接进活动表——计划本身
    /// 就是已排序数组，不需要再排一次队。
    ///
    /// `plan_loop_epoch` 是计划发布时的循环代次，与当前 `loop_epoch` 不同说明该循环在发布后
    /// 被 `release_all_loops` 作废了。
    fn activate_planned(
        &mut self,
        cue: &Command,
        segment_start: u64,
        plan_loop_epoch: u64,
        loop_epoch: u64,
    ) {
        match cue.kind() {
            KIND_ONE_SHOT | KIND_LOOP_START => {
                let is_loop = cue.kind() == KIND_LOOP_START;
                let key = cue.key();
                if is_loop
                    && (plan_loop_epoch != loop_epoch
                        || self.active.has_active_loop(key)
                        || self.pending.has_loop_key(key))
                {
                    return;
                }
                if !is_loop && segment_start.saturating_sub(cue.frame()) >= u64::from(cue.frames())
                {
                    // 一次性音效已经完全错过：不播也不占引用。
                    return;
                }
                let slot = cue.slot();
                self.add_ref(slot);
                self.activate(Voice {
                    slot,
                    frames: cue.frames(),
                    start_frame: cue.frame(),
                    gain: cue.gain(),
                    key,
                    is_loop,
                    release_frame: None,
                    release_after_loop: false,
                    release_end_frame: None,
                });
            }
            KIND_LOOP_RELEASE => {
                self.release_keyed_loop(cue.key(), cue.frame(), segment_start);
            }
            KIND_RELEASE_ALL_LOOPS => self.drop_keyed_voices(),
            _ => {}
        }
    }

    /// 把一个到期的预排程声部移入活动表；满表时偷走最旧的一次性音效。
    fn activate(&mut self, voice: Voice) {
        if self.active.is_full() {
            match self.active.oldest_one_shot() {
                Some(index) => {
                    let stolen = self.active.remove(index);
                    self.release_ref(stolen.slot);
                }
                None => {
                    // 整表被循环音效占满：丢弃新的音效（与旧实现一致，循环音永不被偷）。
                    self.release_ref(voice.slot);
                    return;
                }
            }
        }
        self.active.push(voice);
    }

    /// 混入 `[start_frame, start_frame + frames)` 区间的音效。
    ///
    /// 到期的声部有两个来源：实时命令的待定堆，以及排程计划的游标。两者都按帧推进，
    /// 分段边界取「下一个事件帧」与块尾的较小值。
    pub(crate) fn mix_sfx(
        &mut self,
        scene: Option<&Scene>,
        channels: usize,
        start_frame: u64,
        frames: usize,
        out: &mut [f32],
        loop_epoch: u64,
    ) {
        let end_frame = start_frame.saturating_add(frames as u64);
        let plan = scene.map(|scene| scene.plan.as_ref());
        if let Some(plan) = plan {
            if plan.epoch != self.plan_epoch {
                // 新发布的计划是一条全新的基线：游标从头部重来（旧计划的未执行部分已作废）。
                self.plan_epoch = plan.epoch;
                self.plan_cursor = 0;
            }
        }
        let mut segment_start = start_frame;
        while segment_start < end_frame {
            while let Some(pending) = self.pending.peek() {
                if pending.start_frame > segment_start {
                    break;
                }
                let Some(entry) = self.pending.pop() else {
                    break;
                };
                let voice = entry.voice;
                if !voice.is_loop
                    && segment_start.saturating_sub(voice.start_frame) >= u64::from(voice.frames)
                {
                    // 一次性音效已经完全错过：丢弃并归还引用。
                    self.release_ref(voice.slot);
                    continue;
                }
                self.activate(voice);
            }
            if let Some(plan) = plan {
                while let Some(cue) = plan.cues.get(self.plan_cursor) {
                    if cue.frame() > segment_start {
                        break;
                    }
                    self.plan_cursor += 1;
                    self.activate_planned(cue, segment_start, plan.loop_epoch, loop_epoch);
                }
            }

            let mut segment_end = self
                .pending
                .peek()
                .map_or(end_frame, |pending| pending.start_frame.min(end_frame));
            if let Some(plan) = plan {
                if let Some(cue) = plan.cues.get(self.plan_cursor) {
                    segment_end = segment_end.min(cue.frame().min(end_frame));
                }
            }

            for index in 0..self.active.len {
                let voice = &mut self.active.voices[index];
                if voice.frames == 0 {
                    continue;
                }
                let Some(samples) = scene.and_then(|scene| scene.samples(voice.slot)) else {
                    continue;
                };
                let sample_frames = samples.len() / channels;
                let usable = (voice.frames as usize).min(sample_frames);
                if usable == 0 {
                    continue;
                }
                let voice_start = segment_start.max(voice.start_frame);
                if let Some(release) = voice.release_frame {
                    let release_position = voice_start.max(release);
                    if release_position < segment_end {
                        voice.release_after_loop = true;
                        if voice.release_end_frame.is_none() {
                            let relative = release_position.saturating_sub(voice.start_frame);
                            let loop_frames = u64::from(voice.frames);
                            voice.release_end_frame = Some(
                                voice.start_frame + (relative / loop_frames + 1) * loop_frames,
                            );
                        }
                    }
                }
                let mut voice_end = segment_end;
                if !voice.is_loop {
                    voice_end = voice_end.min(voice.start_frame.saturating_add(usable as u64));
                } else if voice.release_after_loop {
                    if let Some(release_end) = voice.release_end_frame {
                        voice_end = voice_end.min(release_end);
                    }
                }
                if voice_end <= voice_start {
                    continue;
                }
                for position in voice_start..voice_end {
                    let relative = (position - voice.start_frame) as usize;
                    let sample_frame = if voice.is_loop {
                        relative % usable
                    } else {
                        relative
                    };
                    let output_start = ((position - start_frame) as usize) * channels;
                    let sample_start = sample_frame * channels;
                    for channel in 0..channels {
                        out[output_start + channel] += samples[sample_start + channel] * voice.gain;
                    }
                }
            }
            segment_start = segment_end;
        }

        // 回收本块内结束的声部（一次性音效播完 / 循环音效释放后走完本轮迭代）。
        let end_position = end_frame;
        let mut keep = 0usize;
        for index in 0..self.active.len {
            let voice = self.active.voices[index];
            let alive = if voice.is_loop {
                !voice.release_after_loop
                    || voice.release_end_frame.is_none_or(|end| end_position < end)
            } else {
                end_position < voice.start_frame.saturating_add(u64::from(voice.frames))
            };
            if alive {
                if keep != index {
                    self.active.voices[keep] = voice;
                }
                keep += 1;
            } else {
                self.release_ref(voice.slot);
            }
        }
        self.active.len = keep;
    }
}

impl PendingHeap {
    /// 原地重建堆序（只在 `release_all_loops` 删除元素后使用）。
    fn rebuild(&mut self) {
        if self.len < 2 {
            return;
        }
        let mut index = self.len / 2;
        while index > 0 {
            index -= 1;
            let mut cursor = index;
            loop {
                let left = cursor * 2 + 1;
                let right = left + 1;
                let mut smallest = cursor;
                if left < self.len && comes_before(&self.entries[left], &self.entries[smallest]) {
                    smallest = left;
                }
                if right < self.len && comes_before(&self.entries[right], &self.entries[smallest]) {
                    smallest = right;
                }
                if smallest == cursor {
                    break;
                }
                self.entries.swap(cursor, smallest);
                cursor = smallest;
            }
        }
    }
}
