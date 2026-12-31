//! 模拟端到渲染端的快照信箱：有界三缓冲，只保留最新一份。
//!
//! `rb-sim` 发布最新快照，`rb-render` 每帧经 [`Consumer::refresh`] 取最新一份；中间没被取走
//! 的旧帧在下次发布时被覆盖丢弃。因此渲染停摆多久都不会积压。停摆期间写端**不生产**中间
//! 场景，只把「当前应有的逻辑帧」记在信箱上（[`Publisher::note_frame`]）；读端据此判断手里
//! 那份是否已经过期：过期就丢掉、不替换上一帧，并叫醒写端按当前时刻补一份，这样恢复后的第
//! 一份可绘制画面就是当前时刻，而不是排队的旧帧。两端都不持锁、不等待：读端在没有新数据时
//! 立刻返回，由调用方决定复用上一份画面。
//!
//! 安全性由类型保证：[`mailbox`] 只产出**一个**不可 `Clone` 的写端和一个不可 `Clone` 的
//! 读端，所有触碰槽数据的操作都要求 `&mut self`，所以安全 Rust 构造不出并发的第二个写端或
//! 读端；跨端移交槽位只经 `shared` 上的 Acquire/Release swap，[`Consumer::latest`] 把值整体
//! 移出槽位、不留下任何引用。
//!
//! 本模块不依赖 Android，主机测试直接驱动它与 [`crate::sim_channel`] 做真实交错验证。

use std::cell::UnsafeCell;
use std::sync::atomic::{AtomicI32, AtomicI64, AtomicU32, AtomicU64, AtomicU8, Ordering};
use std::sync::{Arc, Mutex};

use rbviewer_core::hud::HudFrame;
use rbviewer_core::Scene;

use crate::session::Phase;

/// 槽位数固定为 3：写端私有、信箱（最新已发布）、读端私有。
const SLOTS: usize = 3;
/// 槽位索引只占低 2 位。
const INDEX_MASK: u8 = 0b11;
/// `shared` 的第 4 位：信箱里有读端还没取走的数据。
const FRESH: u8 = 0b100;
/// `shared` 的第 5 位：读端丢弃了过期快照，请写端立刻按当前时刻补一份。
const REFRESH: u8 = 0b1000;

/// 三个槽的共享部分。它不对外暴露任何方法：槽数据只能经 [`Publisher`] / [`Consumer`] 访问。
struct Shared<T> {
    slots: [UnsafeCell<Option<T>>; SLOTS],
    /// 低 2 位是信箱槽索引，第 4 位是「信箱比读端新」，第 5 位是「读端要求补一份」。
    /// 两端都只用 `swap` / `fetch_and` 改它。
    shared: AtomicU8,
    /// 写端推进到的装载流水号；与快照自己的 `serial` 不一致即视为过期。
    logical_serial: AtomicU64,
    /// 写端推进到的最新逻辑步。停摆期间不生产场景，但它每步都更新，是「当前应有的那一帧」。
    logical_step: AtomicI32,
    /// 读端回收的旧场景：写端下一次生产场景时取走复用它的 Vec 容量。
    ///
    /// 两端都只 `try_lock`：回收是锦上添花，碰巧另一端在动它就放过，绝不为了复用容量阻塞。
    spare: Mutex<Option<Scene>>,
    /// 显示端下一帧读快照的单调时刻（纳秒）；`0` 表示没有显示采样请求。
    ///
    /// 只是单向提示：读端写完就走，写端什么时候看随它自己安排，两端都不为它等待。
    display_target_ns: AtomicI64,
}

// SAFETY: `Shared` 没有任何公开访问路径。写端只碰自己的私有槽、读端只碰自己的私有槽，且都
// 要求 `&mut self`；两端由 `mailbox()` 各产出一份、都不可 `Clone`，因此不存在并发访问同一槽
// 的安全 Rust 代码。信箱槽的移交由 `shared` 的 Acquire/Release swap 建立 happens-before，
// 而 `latest` 把值移出槽位后不留引用，写端之后覆盖该槽不会碰到读端仍在使用的数据。
unsafe impl<T: Send> Sync for Shared<T> {}

/// 快照信箱的写端：唯一且不可克隆（模拟线程持有）。
pub struct Publisher<T> {
    inner: Arc<Shared<T>>,
    /// 本端私有的槽位索引，只有自己用。
    write_slot: usize,
}

/// 快照信箱的读端：唯一且不可克隆（渲染线程持有）。
pub struct Consumer<T> {
    inner: Arc<Shared<T>>,
    /// 本端私有的槽位索引，只有自己用。
    read_slot: usize,
}

/// 建一对快照信箱的两端：各一份，不可克隆。
pub fn mailbox<T>() -> (Publisher<T>, Consumer<T>) {
    let inner = Arc::new(Shared {
        slots: [
            UnsafeCell::new(None),
            UnsafeCell::new(None),
            UnsafeCell::new(None),
        ],
        shared: AtomicU8::new(0),
        logical_serial: AtomicU64::new(0),
        logical_step: AtomicI32::new(0),
        spare: Mutex::new(None),
        display_target_ns: AtomicI64::new(0),
    });
    (
        Publisher {
            inner: Arc::clone(&inner),
            write_slot: 1,
        },
        Consumer {
            inner,
            read_slot: 2,
        },
    )
}

impl<T> Publisher<T> {
    /// 发布一份新快照。写端私有槽里没被取走的旧值在这里被丢弃。
    pub fn publish(&mut self, value: T) {
        let write = self.write_slot;
        // SAFETY: `write` 是本写端私有的槽，同一时刻只有这里写它；读端不会碰它。
        unsafe { *self.inner.slots[write].get() = Some(value) };
        // 把自己的槽放上信箱，取回旧信箱作为下一轮的私有槽；同时置 FRESH 通知读端。
        let previous = self
            .inner
            .shared
            .swap(write as u8 | FRESH, Ordering::AcqRel);
        self.write_slot = usize::from(previous & INDEX_MASK);
    }

    /// 信箱里是否还有读端没取走的快照。
    ///
    /// 写端据此按需产出：渲染端还没取走上一份时不再生产新场景，停摆期间零产出、零分配。
    pub fn pending(&self) -> bool {
        self.inner.shared.load(Ordering::Acquire) & FRESH != 0
    }

    /// 记录写端推进到的装载流水号：换局之后旧局的快照立刻算过期。
    pub fn note_serial(&self, serial: u64) {
        self.inner.logical_serial.store(serial, Ordering::Release);
    }

    /// 记录写端推进到的最新逻辑步。
    ///
    /// 每一步都要调用，即使这一步没有生产场景（渲染停摆就是这种情况）：它是读端判断
    /// 「手里那份过期了没有」的唯一依据。
    pub fn note_step(&self, step: i32) {
        self.inner.logical_step.store(step, Ordering::Release);
    }

    /// 写端推进到的最新逻辑步（诊断与测试用）。
    #[cfg(test)]
    pub fn logical_step(&self) -> i32 {
        self.inner.logical_step.load(Ordering::Acquire)
    }

    /// 显示端下一帧读快照的单调时刻；`None` 表示它还没登记过（没有 VSync）。
    pub fn display_target(&self) -> Option<i64> {
        match self.inner.display_target_ns.load(Ordering::Acquire) {
            0 => None,
            target => Some(target),
        }
    }

    /// 读端是否丢弃过过期快照并要求立刻补一份；取走即清零。
    pub fn take_refresh_request(&mut self) -> bool {
        self.inner.shared.fetch_and(!REFRESH, Ordering::AcqRel) & REFRESH != 0
    }

    /// 取走读端归还的旧场景，供下一次生产复用它的 Vec 容量。
    ///
    /// 只 `try_lock`：读端正巧在归还它的这一瞬就拿不到，退回新建一份，绝不阻塞模拟线程。
    pub fn take_spare(&mut self) -> Option<Scene> {
        self.inner
            .spare
            .try_lock()
            .ok()
            .and_then(|mut slot| slot.take())
    }
}

impl<T> Consumer<T> {
    /// 登记显示端下一帧读快照的单调时刻（纳秒）。
    ///
    /// 渲染线程在每次 VSync 回调里写「本次 VSync + 显示周期」，模拟线程据此把一次显示
    /// 采样唤醒排到那之前，产出一份采样在该时刻的亚步场景。这里只写一个原子量，不等待
    /// 写端，也不改变信箱里的任何东西。
    pub fn request_sample(&self, target_ns: i64) {
        self.inner
            .display_target_ns
            .store(target_ns, Ordering::Release);
    }

    /// 取走最新发布的快照。没有新数据时立刻返回 `None`，不等待。
    pub fn latest(&mut self) -> Option<T> {
        if self.inner.shared.load(Ordering::Acquire) & FRESH == 0 {
            return None;
        }
        let read = self.read_slot;
        let previous = self.inner.shared.swap(read as u8, Ordering::AcqRel);
        let read = usize::from(previous & INDEX_MASK);
        self.read_slot = read;
        // SAFETY: `read` 是刚换回来的旧信箱槽，数据此刻归读端独占；`take` 把值整体移出，
        // 槽里留下 `None`，写端下一次拿到这个槽时只是覆盖一个空槽。
        unsafe { (*self.inner.slots[read].get()).take() }
    }
}

impl Consumer<SimSnapshot> {
    /// 渲染端每帧的读入口：取最新快照，过期就丢弃并请模拟端立刻补一份。
    ///
    /// 返回 `true` 表示 `drawn` 现在可以画：要么刚换上了新快照，要么没有新快照、沿用手里的
    /// 一份（高刷屏上一份画两帧）。返回 `false` 表示这一帧没有可用画面：信箱里那份已经过期
    /// （被丢弃）或者沿用不起手里的旧画面，`drawn` 不被替换，本帧不该绘制。两种情况都会在
    /// 信箱上留下补发请求，写端下个 tick 立刻按当前时刻生产（调用方通常还会顺手叫醒它）。
    ///
    /// 过期门限是 **1 个逻辑步**（另加装载流水号必须一致）。逻辑步与显示刷新并不同步，渲染
    /// 端常常正好比模拟端晚一步；如果差一步就丢弃，渲染端每次抢先都会把刚产出的快照扔掉、
    /// 写端又总在重造，形成饿死。所以落后不超过一步的快照仍然照画。
    pub fn refresh(&mut self, drawn: &mut Option<SimSnapshot>) -> bool {
        let serial = self.inner.logical_serial.load(Ordering::Acquire);
        let step = self.inner.logical_step.load(Ordering::Acquire);
        let expired = |snapshot: &SimSnapshot| {
            snapshot.serial != serial || step.saturating_sub(snapshot.step) > 1
        };
        let Some(snapshot) = self.latest() else {
            // 没有新快照：手里的旧画面还能复用就画，已经过期（换局后或落后太多）就停一帧。
            match drawn.as_ref() {
                Some(previous) if !expired(previous) => return true,
                Some(_) => {
                    self.inner.shared.fetch_or(REFRESH, Ordering::AcqRel);
                    return false;
                }
                None => return true,
            }
        };
        if expired(&snapshot) {
            // 过期：连同它的场景一起回收，调用方手里的 `drawn` 保持不动。
            self.recycle(snapshot);
            self.inner.shared.fetch_or(REFRESH, Ordering::AcqRel);
            return false;
        }
        // 被顶替的上一份已经画过了，把它的场景交回写端复用。
        if let Some(previous) = drawn.replace(snapshot) {
            self.recycle(previous);
        }
        true
    }

    /// 归还一个不再使用的快照里的场景。
    ///
    /// 只 `try_lock`：写端正巧在取它的这一瞬就放过（场景照常释放），回收不是硬需求。
    fn recycle(&self, mut snapshot: SimSnapshot) {
        if let Some(scene) = snapshot.scene.take() {
            if let Ok(mut slot) = self.inner.spare.try_lock() {
                *slot = Some(scene);
            }
        }
    }
}

/// 会话身份，渲染端据此配置判定环与半场（对应改动前的 `Presenter::attach_session`）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SessionView {
    /// 装载流水号，与 `nativeLoadSong` 返回的一致。
    pub serial: u64,
    pub player_side: u8,
    pub shows_opponent: bool,
    /// 判定环个数：BASIC/MEDIUM 两环，其余难度三环。
    pub rings: u8,
}

impl Default for SessionView {
    fn default() -> Self {
        Self {
            serial: 0,
            player_side: 0,
            shows_opponent: false,
            rings: 3,
        }
    }
}

/// 结算演出时刻表。结算按自己的 60 Hz 时间线走，与谱面时钟无关。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ResultView {
    /// 结算时间线的 60 Hz tick。
    pub tick: i32,
    /// 本地成绩段位索引（`Role::RESULT_RANKS`）。
    pub rank: usize,
    /// 对手成绩段位索引。
    pub opponent_rank: usize,
    /// 是否通关（决定结算标题动画）。
    pub clear: bool,
    /// 入场动画帧；已按「跳过入场」状态钳制到末帧。
    pub entrance_tick: i32,
}

/// 一个逻辑步的快照。
pub struct SimSnapshot {
    /// 装载流水号。
    pub serial: u64,
    /// 本快照对应的逻辑步（与 `hud.words()[46]` 同源），信箱据此判断它有没有过期。
    pub step: i32,
    pub phase: Phase,
    /// 本步场景。所有权随快照交给渲染端，渲染端画完即丢。
    pub scene: Option<Scene>,
    /// 与本场景同一时刻的 HUD 帧：`renderer.render` 之前的原生 HUD 接线点。
    pub hud: Option<HudFrame>,
    /// 会话身份。
    pub view: SessionView,
    /// 结算演出信息，仅 `Ended` 有。
    pub result: Option<ResultView>,
}

/// 渲染端回传给模拟端的少量状态：结算插画是否可用、入场动画帧数。
///
/// 只影响 `state_json` 的插画标记与结算入场 tick，不参与判定、不参与计分。
pub struct RenderFeedback {
    /// 低 4 位依次是 rank / record / title / rival 插画是否可用。
    available: AtomicU32,
    /// 入场动画的总帧数。
    entrance_frames: AtomicU32,
}

impl RenderFeedback {
    pub fn new() -> Self {
        Self {
            available: AtomicU32::new(0),
            entrance_frames: AtomicU32::new(0),
        }
    }

    /// 由渲染端写入；返回本次是否真的有变化。
    pub fn set(&self, available: [bool; 4], entrance_frames: usize) -> bool {
        let mut bits = 0u32;
        for (index, usable) in available.into_iter().enumerate() {
            bits |= u32::from(usable) << index;
        }
        let frames = u32::try_from(entrance_frames).unwrap_or(u32::MAX);
        let previous_bits = self.available.swap(bits, Ordering::AcqRel);
        let previous_frames = self.entrance_frames.swap(frames, Ordering::AcqRel);
        previous_bits != bits || previous_frames != frames
    }

    pub fn available(&self) -> [bool; 4] {
        let bits = self.available.load(Ordering::Acquire);
        std::array::from_fn(|index| bits & (1 << index) != 0)
    }

    pub fn entrance_frames(&self) -> usize {
        self.entrance_frames.load(Ordering::Acquire) as usize
    }
}

impl Default for RenderFeedback {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_latest_snapshot_survives_a_stall() {
        let (mut publisher, mut consumer) = mailbox::<u32>();
        for value in 0..12 {
            publisher.publish(value);
        }
        // 停摆期间发布的 11 份旧帧都被覆盖丢弃，读端只拿到最新一份。
        assert!(publisher.pending());
        assert_eq!(consumer.latest(), Some(11));
        // 取完之后没有新数据，读端立刻得到 None 而不是等待。
        assert!(!publisher.pending());
        assert_eq!(consumer.latest(), None);
        assert_eq!(consumer.latest(), None);
    }

    #[test]
    fn interleaved_publish_and_read_never_goes_back_in_time() {
        let (mut publisher, mut consumer) = mailbox::<u32>();
        let mut last_read = None;
        for round in 0..100u32 {
            publisher.publish(round);
            // 隔几轮读一次，模拟渲染帧率低于逻辑步频。
            if round % 3 == 0 {
                let value = consumer.latest().expect("刚发布就应当可读");
                assert!(value <= round);
                assert!(last_read.is_none_or(|last| value > last));
                last_read = Some(value);
            }
        }
        // 99 是 3 的倍数，最后一轮已经取走，信箱此刻是空的。
        assert_eq!(last_read, Some(99));
        assert_eq!(consumer.latest(), None);
    }

    #[test]
    fn slots_stay_bounded_while_the_consumer_is_far_behind() {
        let (mut publisher, mut consumer) = mailbox::<u64>();
        let producer = std::thread::spawn(move || {
            for value in 0..20_000u64 {
                publisher.publish(value);
            }
            // 写端只在 3 个槽之间轮转，消费再慢也不会积压：两个私有槽 + 一个信箱。
            publisher
        });
        let mut last = None;
        // 读端故意比写端慢得多：中间帧被覆盖丢弃是预期行为，且读数绝不倒退。
        for _ in 0..400 {
            if let Some(value) = consumer.latest() {
                assert!(last.is_none_or(|last| value > last), "快照倒退");
                last = Some(value);
                if value == 19_999 {
                    break;
                }
            } else {
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
        }
        let publisher = producer.join().expect("写端线程");
        assert_eq!(last, Some(19_999), "最后一帧必须可见");
        // 取走之后信箱是空的，不会回放排队的旧帧。
        assert_eq!(consumer.latest(), None);
        assert!(!publisher.pending());
    }

    #[test]
    fn feedback_round_trips_and_reports_changes_once() {
        let feedback = RenderFeedback::new();
        assert_eq!(feedback.available(), [false; 4]);
        assert_eq!(feedback.entrance_frames(), 0);
        assert!(feedback.set([true, false, true, false], 42));
        assert_eq!(feedback.available(), [true, false, true, false]);
        assert_eq!(feedback.entrance_frames(), 42);
        // 同样的取值不算变化，模拟端因此不必重复重建状态 JSON。
        assert!(!feedback.set([true, false, true, false], 42));
        assert!(feedback.set([true, false, true, true], 42));
    }
}
