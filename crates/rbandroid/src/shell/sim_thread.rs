//! `rb-sim` 线程：独占 `Session` 的宿主。
//!
//! 它只做三件事：消费触摸与控制命令、按逻辑步边界推进模拟、把最新快照写进三缓冲。渲染端
//! 卡多久都与它无关——它不等渲染端，也不与渲染端共享任何锁。

use super::*;
use crate::sim_channel::{looper_timeout, SimChannel};
use crate::snapshots::Publisher;
use rbaudio::{Pcm, PitchMode};
use rbtime::TempoMap;

/// 没有定时任务时（Ready / Paused）的兜底唤醒间隔：只是防止线程永久挂在 looper 上。
const IDLE_WATCHDOG: Duration = Duration::from_millis(250);

/// 设备音频 sink 工厂：真正的 AAudio 输出只在模拟线程里创建，输出流不出这个线程。
fn make_sink(
    pcm: Option<Arc<Pcm>>,
    lead_s: f64,
    tempo: TempoMap,
    pitch: PitchMode,
    muted: bool,
) -> Box<dyn session::AudioSink> {
    crate::audio::sink_for_with_tempo(pcm, lead_s, sfx_bank(), tempo, pitch, muted)
}

pub(super) fn run(
    rx: Receiver<SimCommand>,
    touches: Receiver<RawTouch>,
    publisher: Publisher<SimSnapshot>,
    state: StateCell,
    feedback: Arc<RenderFeedback>,
    looper: ThreadLooper,
) {
    // ADPF 的帧预算会话要报告本线程的 tid（渲染端那份由渲染线程登记）。
    crate::adpf::register_sim();
    let monotonic = SystemMonotonic;
    let make: crate::sim_channel::SinkFactory = Box::new(make_sink);
    let mut channel = SimChannel::new(publisher, state, feedback, make);
    let mut surface = None;
    loop {
        // 1. 等到下一次该醒来的时刻：逻辑步边界、结算 60 Hz 或兜底超时；触摸与控制命令
        //    由各自的唤醒打断这次等待。`looper_timeout` 向上取整到毫秒，避免亚毫秒的边界
        //    被 `ALooper` 截成 0 超时而变成忙等。
        let now_ns = monotonic.now_ns();
        let wait = channel
            .next_wait(now_ns)
            .unwrap_or(IDLE_WATCHDOG)
            .min(IDLE_WATCHDOG);
        if let Err(error) = looper.poll_once_timeout(looper_timeout(wait)) {
            error!("sim looper failed: {error}");
            return;
        }
        // 2. 触摸先落地：它走专用通道，永远排在控制命令之前被消费。
        while let Ok(raw) = touches.try_recv() {
            channel.push_touch(raw);
        }
        loop {
            match rx.try_recv() {
                Ok(command) => {
                    if matches!(command, SimCommand::LoadSession(_)) {
                        // 新装载落地之前不再对外暴露上一局的 HUD 帧。
                        clear_hud_frame();
                    }
                    channel.command(command, monotonic.now_ns());
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    info!("shell dropped; sim thread exits");
                    return;
                }
            }
        }
        // 3. 表面尺寸只影响触摸反投影，用原子量交接，不占命令队列。
        if let Some((width, height)) = surface_size() {
            if surface != Some((width, height)) {
                surface = Some((width, height));
                channel.set_surface(width, height);
            }
        }
        // 4. 推进模拟并按需发布最新快照。
        if let Some(hud) = channel.tick(monotonic.now_ns(), crate::shell::bigbang_shake()) {
            publish_hud_frame(hud);
        }
        // 5. 每 2 秒一条汇总遥测（音频 XRun 由本线程读，渲染耗时由渲染线程记）。
        let xruns = channel.audio_xruns();
        crate::telemetry::TELEMETRY.log_if_due(monotonic.now_ns(), xruns);
    }
}
