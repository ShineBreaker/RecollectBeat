//! 模拟通道的主机端验证：真实 `Session` + 真实快照信箱，渲染端停摆 200 ms 时模拟与触摸
//! 必须照常推进，恢复后拿到的必须是当前时刻的一份，而不是排队的旧帧。

use super::*;
use crate::input::{RawTouch, TouchAction};
use crate::session::SilentSink;
use crate::snapshots::{mailbox, Consumer};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU64, Ordering};
use std::sync::mpsc::sync_channel;
use std::time::Instant;

const SYNTHETIC: &str = include_str!("../../../../viewer/tests/fixtures/synthetic.json");

/// 静音 sink：主机上没有音频设备，时钟退回单调时钟，其余路径与设备一致。
fn sink() -> SinkFactory {
    Box::new(|_pcm, _lead, _tempo, _pitch, _muted| Box::new(SilentSink::new(48_000)))
}

fn write_song_dir(tag: &str, chart: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("rbandroid-sim-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("notes_medium.json"), chart).unwrap();
    std::fs::write(
        dir.join("song.json"),
        r#"{"format":1,"id":"synthetic","title":"Synthetic","artist":"Fixture","version":0,"levels":{"m":5},"charts":{"m":"notes_medium.json"},"cover":null,"audio":null}"#,
    )
    .unwrap();
    dir
}

fn note(id: i32, starttime: i32) -> serde_json::Value {
    note_with_flytime(id, starttime, 2300)
}

/// `starttime` 与 `flytime` 都是毫秒（`starttime: 1800` 就是第 108 个逻辑步）。
fn note_with_flytime(id: i32, starttime: i32, flytime: i32) -> serde_json::Value {
    serde_json::json!({
        "starttime": starttime,
        "flytime": flytime,
        "id": id,
        "source": -1,
        "numreflectnotes": 0,
        "reflectnotes": [],
        "numalsoreflectednotes": 0,
        "side": 0,
        "istop": 0,
        "type": 0,
        "lolength": 0,
        "position": 3,
        "isset": 0,
        "magicnumber": 16,
        "chainlastid": -1,
        "chainnextid": -1,
        "chainid": 0,
        "chaindeltatime": 0
    })
}

/// 三个本地 note，到达间隔 0.9 s，足够覆盖 200 ms 的渲染停摆。
fn three_notes() -> String {
    let notes: Vec<_> = (0..3).map(|index| note(index, index * 900)).collect();
    serde_json::json!({
        "header": 1179009618,
        "type": 20,
        "startbpm": 120.0,
        "length": 6000,
        "numnotes": notes.len(),
        "numbpmchanges": 0,
        "numgeneratednotes": notes.len(),
        "numsopoints": 0,
        "notes": notes,
        "bpmchanges": [],
        "sopoints": []
    })
    .to_string()
}

/// 与 `nativeLoadSong` 同一条装载路径：谱面 + 静音 sink + 全局设置快照。
fn load_command(dir: &Path, serial: u64, autoplay: bool) -> SimCommand {
    let loaded = crate::song::load_dir(dir, "m").unwrap();
    SimCommand::LoadSession(Box::new(SimLoad {
        load: Box::new(LoadSong {
            serial,
            record_path: dir.join("record.json"),
            other_record: None,
            collection_enabled: false,
            loaded,
            player_side: 0,
            hi_speed: 1.0,
            gauge_mode: rbsim::GaugeMode::Standard,
            opponent_opacity_percent: 0,
            autoplay,
            judge_area_percent: 100,
            audio_offset_ms: 0,
            vertical_fall: false,
            infinite_just_reflec: false,
            opponent_level: 10,
            opponent_just_reflec: true,
            mods: rbsim::Mods::default(),
            replay_trace: None,
            pcm: None,
        }),
        sfx_config: SfxConfig {
            hit_gain: 1.0,
            correct_gain: 0.0,
        },
        rival_sfx_enabled: false,
        perspective: PlayfieldPerspective::default(),
        animations: None,
    }))
}

struct Harness {
    channel: SimChannel,
    consumer: Consumer<SimSnapshot>,
    state: StateCell,
    dir: PathBuf,
    lead_s: f64,
}

impl Harness {
    fn new(tag: &str, chart: &str, autoplay: bool) -> Self {
        let dir = write_song_dir(tag, chart);
        let (publisher, consumer) = mailbox::<SimSnapshot>();
        let state: StateCell = Arc::new(Mutex::new(String::from("{\"phase\":\"ready\"}")));
        let feedback = Arc::new(RenderFeedback::new());
        let mut channel = SimChannel::new(publisher, Arc::clone(&state), feedback, sink());
        channel.command(load_command(&dir, 1, autoplay), 0);
        channel.set_surface(768, 1360);
        let lead_s = channel
            .session
            .as_ref()
            .map(|session| -session.first_time())
            .expect("装载必须成功");
        Self {
            channel,
            consumer,
            state,
            dir,
            lead_s,
        }
    }

    /// note 到达的单调时刻（纳秒）：前导 + 谱面到达时间。
    fn arrival_ns(&self, index: usize) -> i64 {
        let session = self.channel.session.as_ref().unwrap();
        ((self.lead_s + session.arrival_time_s(index)) * 1e9).round() as i64
    }

    /// 在 note 到达的准确时刻按下，落在它的判定点上。
    fn touch_note(&mut self, index: usize) {
        let (x, y) = self
            .channel
            .session
            .as_ref()
            .unwrap()
            .target_point(index)
            .unwrap();
        self.channel.push_touch(RawTouch {
            pointer: 1,
            action: TouchAction::Down,
            x: x as f32,
            y: y as f32,
            event_time_ns: self.arrival_ns(index),
        });
    }

    fn release(&mut self, index: usize) {
        self.channel.push_touch(RawTouch {
            pointer: 1,
            action: TouchAction::Up,
            x: 0.0,
            y: 0.0,
            event_time_ns: self.arrival_ns(index) + 4_000_000,
        });
    }

    /// 快照对应的传输步（HUD 帧 words[46]）：前端每跨一步它就加一。
    fn step_of(snapshot: &SimSnapshot) -> i32 {
        snapshot.hud.expect("快照必带 HUD 帧").words()[46]
    }

    fn phase(&self) -> Option<Phase> {
        self.channel.session.as_ref().map(Session::phase)
    }

    fn pending_touches(&self) -> usize {
        self.channel
            .session
            .as_ref()
            .map_or(0, Session::pending_touches)
    }

    fn state_json(&self) -> serde_json::Value {
        serde_json::from_str(&self.state.lock().unwrap()).unwrap()
    }

    /// 会话当前记录的表面尺寸（触摸反投影用），从会话调试快照里读。
    fn surface(&self) -> [i64; 2] {
        let json: serde_json::Value =
            serde_json::from_str(&self.channel.debug_session_json()).unwrap();
        let axes = json["surface"].as_array().expect("调试快照带 surface");
        [axes[0].as_i64().expect("宽"), axes[1].as_i64().expect("高")]
    }
}

impl Drop for Harness {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

#[test]
fn stalled_consumer_does_not_stop_simulation_or_queue_old_frames() {
    let mut harness = Harness::new("stall", &three_notes(), false);
    harness.channel.command(SimCommand::Play, 0);
    let mut now = 16_700_000u128;
    harness.channel.tick(now, true);
    let mut drawn = None;
    assert!(harness.consumer.refresh(&mut drawn), "首帧必须可用");
    let first = drawn.as_ref().expect("首帧");
    assert_eq!(first.phase, Phase::Playing);
    let first_step = Harness::step_of(first);
    assert_eq!(first.step, first_step, "快照步号与 HUD 传输步同源");
    assert!(!harness.channel.snapshots.pending());

    // 渲染端停摆 200 ms：12 个逻辑步里一次都不取快照。
    let mut hud = None;
    for _ in 0..12 {
        now += 16_700_000;
        hud = harness.channel.tick(now, true);
        assert!(
            harness.channel.snapshots.pending(),
            "渲染端没取走时不应再产出一份场景"
        );
    }
    // 模拟照常推进：Kotlin 轮询的那份实时 HUD 帧（传输步 words[46]）已经往前走。
    let hud = hud.expect("HUD 帧");
    assert!(hud.words()[46] > first_step, "停摆期间逻辑步必须照常推进");

    // 恢复的第一帧：信箱里挂着的那份已经落后 12 步，必须丢弃而不是先画一遍。
    assert!(
        !harness.consumer.refresh(&mut drawn),
        "过期快照必须被丢弃，不能当作恢复后的第一帧"
    );
    assert_eq!(
        Harness::step_of(drawn.as_ref().expect("丢弃不替换上一帧")),
        first_step,
        "丢弃过期帧时不动上一帧"
    );
    assert_eq!(
        harness.channel.snapshots.logical_step(),
        hud.words()[46],
        "停摆期间不产场景，但信箱始终记着当前应有的逻辑帧"
    );
    // 丢弃时已叫醒模拟端：下一次 tick 立刻按当前时刻补一份，不需要再等一个逻辑步。
    harness.channel.tick(now, true);
    assert!(harness.channel.snapshots.pending(), "丢弃后必须立刻补一份");
    assert!(
        harness.consumer.refresh(&mut drawn),
        "补出来的必须是当前时刻"
    );
    let fresh = drawn.as_ref().expect("已更新");
    assert_eq!(fresh.phase, Phase::Playing);
    assert!(fresh.scene.is_some());
    assert!(fresh.hud.is_some());
    assert_eq!(
        Harness::step_of(fresh),
        hud.words()[46],
        "恢复后的第一份可绘制快照必须是当前逻辑步，而不是停摆时的旧帧"
    );
    assert!(
        harness.consumer.latest().is_none(),
        "信箱里只保留最新一份，旧帧不排队"
    );
    // 停摆之后（或任何时刻）的相位切换都立刻可见。
    harness.channel.command(SimCommand::Pause, now);
    harness.channel.tick(now, true);
    assert_eq!(harness.state_json()["phase"], "paused");
    assert!(harness.consumer.refresh(&mut drawn), "相位切换必须立刻发布");
    let paused = drawn.as_ref().expect("已更新");
    assert_eq!(paused.phase, Phase::Paused);
    assert!(paused.scene.is_some());
}

#[test]
fn touches_judge_while_the_render_consumer_is_stalled() {
    let mut harness = Harness::new("judge", &three_notes(), false);
    harness.channel.command(SimCommand::Play, 0);
    let mut now = 16_700_000u128;
    harness.channel.tick(now, true);
    // 渲染端全程只取了一次，之后一直停着：下面三次判定都与渲染无关。
    let _ = harness.consumer.latest();
    let mut just = 0;
    for index in 0..3 {
        let arrival = u128::try_from(harness.arrival_ns(index)).unwrap();
        while now < arrival {
            now = (now + 16_700_000).min(arrival);
            harness.channel.tick(now, true);
        }
        harness.touch_note(index);
        now += 16_700_000;
        harness.channel.tick(now, true);
        harness.release(index);
        now += 16_700_000;
        let hud = harness.channel.tick(now, true).expect("HUD 帧");
        just = hud.words()[16];
    }
    // 三次准点触摸全部判成 JUST，且 HUD 帧（words[16] = JUST 计数）立刻反映。
    assert_eq!(just, 3, "停摆期间触摸必须照常判定并写进 HUD 帧");
    assert_eq!(harness.pending_touches(), 0, "触摸必须被逻辑步消费完");
    assert!(
        harness.channel.snapshots.pending(),
        "渲染端没取走，所以一直挂着同一份快照"
    );
}

#[test]
fn a_fresh_scene_is_produced_only_after_the_consumer_took_the_previous_one() {
    let mut harness = Harness::new("gate", &three_notes(), true);
    harness.channel.command(SimCommand::Play, 0);
    let mut now = 16_700_000u128;
    harness.channel.tick(now, true);
    let first = harness.consumer.latest().expect("首帧");
    for _ in 0..5 {
        now += 16_700_000;
        harness.channel.tick(now, true);
        assert!(
            harness.channel.snapshots.pending(),
            "上一份没被取走就不产出新场景"
        );
    }
    let taken = harness.consumer.latest().expect("取走停摆前的最后一份");
    assert!(Harness::step_of(&taken) > Harness::step_of(&first));
    now += 16_700_000;
    harness.channel.tick(now, true);
    let next = harness.consumer.latest().expect("取走后必须马上补一份");
    assert!(
        Harness::step_of(&next) > Harness::step_of(&taken),
        "补出来的必须是新的一步"
    );
    assert!(
        Harness::step_of(&next) - Harness::step_of(&first) >= 6,
        "产出频率跟着消费走，不积压历史帧"
    );
}

/// 把时间推进到恰好跨过下一个逻辑步边界：`next_wait` 给出的就是到边界的时长，多给 0.2 ms
/// 保证真的跨过去，又远小于一个步长，所以一次调用只推进一个逻辑步（不受固定步长相位影响）。
fn cross_one_step(harness: &mut Harness, now: &mut u128) {
    let wait = harness.channel.next_wait(*now).expect("Playing 有定时唤醒");
    *now += wait.as_nanos() + 200_000;
    harness.channel.tick(*now, true);
}

#[test]
fn refresh_tolerates_a_one_step_lag_so_the_renderer_never_starves() {
    let mut harness = Harness::new("lag", &three_notes(), true);
    harness.channel.command(SimCommand::Play, 0);
    let mut now = 16_700_000u128;
    harness.channel.tick(now, true);
    let mut drawn = None;
    assert!(harness.consumer.refresh(&mut drawn), "首帧可用");
    let first_step = Harness::step_of(drawn.as_ref().expect("首帧"));

    // 一步：上一份已被取走，信箱空着，这一步会生产；再推进一步让它落后（信箱已满，不生产）。
    cross_one_step(&mut harness, &mut now);
    assert!(
        harness.channel.snapshots.pending(),
        "取走上一份后应当补出新一份"
    );
    cross_one_step(&mut harness, &mut now);
    let expected = harness.channel.snapshots.logical_step();
    // 正好落后一步的快照仍然照画，否则渲染端每次抢先都会扔掉刚产出的快照、写端总在重造而饿死。
    assert!(harness.consumer.refresh(&mut drawn), "落后一步必须仍可用");
    let accepted = drawn.as_ref().expect("已更新");
    assert_eq!(expected - Harness::step_of(accepted), 1, "恰好落后一步");
    assert!(Harness::step_of(accepted) > first_step);

    // 落后两步以上就必须丢弃，不能画明显过期的画面。
    for _ in 0..3 {
        cross_one_step(&mut harness, &mut now);
    }
    let expected = harness.channel.snapshots.logical_step();
    let before_drop = Harness::step_of(drawn.as_ref().expect("仍持有上一份"));
    assert!(expected - before_drop >= 2);
    assert!(!harness.consumer.refresh(&mut drawn), "落后两步必须丢弃");
    assert_eq!(
        Harness::step_of(drawn.as_ref().expect("丢弃不替换上一份")),
        before_drop
    );
    // 丢弃之后、写端还没补出新一份之前，手里的画面同样已经过期，不能接着画。
    assert!(
        !harness.consumer.refresh(&mut drawn),
        "补发到货之前不画过期画面"
    );
    // 写端补一份之后立刻恢复可画。
    cross_one_step(&mut harness, &mut now);
    assert!(
        harness.consumer.refresh(&mut drawn),
        "补出来的新一份必须可用"
    );
}

#[test]
fn touch_wake_within_a_step_produces_no_scene() {
    let mut harness = Harness::new("touchgate", &three_notes(), false);
    harness.channel.command(SimCommand::Play, 0);
    // 落在第一个音符到达前几十毫秒：前导结束，触摸会被会话接受。
    let now = u128::try_from(harness.arrival_ns(0)).unwrap() - 40_000_000;
    harness.channel.tick(now, true);
    let mut drawn = None;
    assert!(harness.consumer.refresh(&mut drawn), "首帧可用");
    let before = drawn.as_ref().expect("首帧").step;

    // 步内唤醒：时间只走半个逻辑步，触摸被会话收下但这一步还没走到。
    let wait = harness.channel.next_wait(now).expect("Playing 有定时唤醒");
    assert!(
        wait >= Duration::from_millis(1),
        "唤醒间隔不得小于 ALooper 粒度"
    );
    let mid = now + wait.as_nanos() / 2;
    let (x, y) = harness
        .channel
        .session
        .as_ref()
        .expect("会话")
        .target_point(0)
        .expect("第一个音符的判定点");
    harness.channel.push_touch(RawTouch {
        pointer: 1,
        action: TouchAction::Down,
        x: x as f32,
        y: y as f32,
        event_time_ns: i64::try_from(mid).unwrap(),
    });
    assert_eq!(harness.pending_touches(), 1, "触摸真的进了会话");
    let hud = harness.channel.tick(mid, true).expect("HUD 帧");
    assert_eq!(
        hud.words()[46],
        before,
        "步内唤醒不推进逻辑步（words[46] 就是逻辑步标记）"
    );
    assert!(
        !harness.channel.snapshots.pending(),
        "步内触摸唤醒不该生产场景"
    );

    // 跨过边界之后才消费触摸并产出下一步。
    harness
        .channel
        .tick(now + wait.as_nanos() + 1_000_000, true);
    assert_eq!(harness.pending_touches(), 0, "逻辑步消费掉触摸");
    assert!(
        harness.channel.snapshots.pending(),
        "跨过逻辑步边界必须产出新场景"
    );
    assert!(harness.consumer.refresh(&mut drawn));
    assert_eq!(drawn.as_ref().expect("已更新").step, before + 1);
}

#[test]
fn state_json_follows_the_session_into_the_result_screen() {
    let mut harness = Harness::new("ended", &three_notes(), true);
    harness.channel.command(SimCommand::Play, 0);
    let mut now = 16_700_000u128;
    let first_hud = harness.channel.tick(now, true).expect("HUD 帧");
    let mut drawn = None;
    assert!(harness.consumer.refresh(&mut drawn), "首帧可用");
    // 游玩期：完整状态 JSON 只在 Play 时重建一次，不随 60 Hz 逻辑步重建（Kotlin 的游玩
    // 指标走 HUD 帧通道）；同时 HUD 的传输步必须照常每步前进。
    let frame_after_play = harness.state_json()["frame"]
        .as_i64()
        .expect("状态 JSON 带 frame");
    for _ in 0..20 {
        now += 16_700_000;
        harness.channel.tick(now, true);
    }
    let hud = harness.channel.session.as_ref().expect("会话").hud_frame(1);
    assert!(
        hud.words()[46] > first_hud.words()[46] + 10,
        "HUD 传输步必须每步前进"
    );
    assert_eq!(
        harness.state_json()["frame"].as_i64().expect("frame"),
        frame_after_play,
        "游玩期不得每步重建完整状态 JSON"
    );

    // 时间走到谱面末尾：这次结束是 `advance` 自己发生的，没有命令进来。
    now += 30_000_000_000;
    harness.channel.tick(now, true);
    assert_eq!(harness.phase(), Some(Phase::Ended));
    let state = harness.state_json();
    assert_eq!(state["phase"], "ended", "结算必须立刻反映到状态 JSON");
    assert_eq!(state["ended"], true);
    // 结算快照立刻发布，带结算时间线。
    assert!(harness.consumer.refresh(&mut drawn), "结算快照必须可用");
    let ended = drawn.as_ref().expect("已更新");
    assert_eq!(ended.phase, Phase::Ended);
    assert!(ended.scene.is_some());
    assert!(ended.result.is_some(), "结算快照必须带演出时间线");
    // 结算按自己的 60 Hz 时间线唤醒，不会挂死在没有定时任务的状态上。
    assert_eq!(
        harness.channel.next_wait(now),
        Some(Duration::from_micros(16_667))
    );
}

#[test]
fn reloading_a_session_reapplies_the_remembered_surface_size() {
    let mut harness = Harness::new("surface", &three_notes(), false);
    assert_eq!(harness.surface(), [768, 1360]);
    // 同尺寸换局：渲染端只在尺寸变化时上报，这一局它不会再调用 set_surface。
    let reload = load_command(&harness.dir, 2, false);
    harness.channel.command(reload, 0);
    assert_eq!(harness.phase(), Some(Phase::Ready));
    assert_eq!(
        harness.surface(),
        [768, 1360],
        "同尺寸换局也必须把表面尺寸套到新会话上"
    );
}

#[test]
fn a_recycled_scene_reuses_the_previous_vec_buffers() {
    let mut harness = Harness::new("reuse", &three_notes(), true);
    harness.channel.command(SimCommand::Play, 0);
    // 落到第二个音符到达的时刻：此时后面的音符正在下落，Vec 才有真实分配。
    let mut now = u128::try_from(harness.arrival_ns(1)).unwrap();
    let mut drawn = None;
    let mut seen = Vec::new();
    let mut non_empty = 0;
    for _ in 0..12 {
        harness.channel.tick(now, true);
        if harness.consumer.refresh(&mut drawn) {
            let scene = drawn
                .as_ref()
                .expect("已更新")
                .scene
                .as_ref()
                .expect("快照必带场景");
            if !scene.notes.is_empty() {
                non_empty += 1;
                let pointer = scene.notes.as_ptr() as usize;
                if !seen.contains(&pointer) {
                    seen.push(pointer);
                }
            }
        }
        now += 16_700_000;
    }
    assert!(non_empty > 0, "这条时间线上必须有可见音符");
    // 归还的 Scene 被写端取走复用：12 步里只需要两块缓冲（读端与写端各一块在轮转），
    // 不归还的话每一步都会是一块新分配。
    assert!(
        seen.len() <= 2,
        "归还的 Scene 必须被复用（12 步只该用 ≤2 块缓冲，实际 {}）",
        seen.len()
    );
}

#[test]
fn looper_timeout_never_truncates_waits_to_zero() {
    // ALooper 的超时是毫秒整数：亚毫秒向下取整会变成 0，pollOnce(0) 立刻返回形成忙等。
    assert_eq!(looper_timeout(Duration::ZERO), Duration::from_millis(1));
    assert_eq!(
        looper_timeout(Duration::from_micros(300)),
        Duration::from_millis(1)
    );
    assert_eq!(
        looper_timeout(Duration::from_millis(1)),
        Duration::from_millis(1)
    );
    assert_eq!(
        looper_timeout(Duration::from_micros(16_667)),
        Duration::from_millis(17)
    );
    assert_eq!(
        looper_timeout(Duration::from_millis(250)),
        Duration::from_millis(250)
    );
}

#[test]
fn real_threads_keep_simulating_and_draining_touches_through_a_render_stall() {
    let dir = write_song_dir("threads", &three_notes());
    let load = load_command(&dir, 1, true);
    let (publisher, mut consumer) = mailbox::<SimSnapshot>();
    let state: StateCell = Arc::new(Mutex::new(String::from("{\"phase\":\"ready\"}")));
    let feedback = Arc::new(RenderFeedback::new());
    let (command_tx, command_rx) = sync_channel::<SimCommand>(64);
    let (touch_tx, touch_rx) = sync_channel::<RawTouch>(256);
    let stop = Arc::new(AtomicBool::new(false));
    // 测试自带的两根探针：模拟线程自己推进到的传输步（words[46]），以及它消化掉的触摸数。
    let live_step = Arc::new(AtomicI32::new(i32::MIN));
    let drained = Arc::new(AtomicU64::new(0));
    // 渲染端丢弃过期快照后由调用方叫醒模拟线程（Android 上是 looper wake）；主机上没有 looper，
    // 模拟线程靠自己的逻辑步边界定时醒（最多一个步长），所以恢复会有一次边界内的等待。
    let started = Instant::now();
    let sim = {
        let stop = Arc::clone(&stop);
        let live_step = Arc::clone(&live_step);
        let drained = Arc::clone(&drained);
        std::thread::spawn(move || {
            let now = || started.elapsed().as_nanos();
            let mut channel = SimChannel::new(publisher, state, feedback, sink());
            channel.command(load, now());
            channel.set_surface(768, 1360);
            channel.command(SimCommand::Play, now());
            while !stop.load(Ordering::Acquire) {
                while let Ok(raw) = touch_rx.try_recv() {
                    channel.push_touch(raw);
                    drained.fetch_add(1, Ordering::AcqRel);
                }
                while let Ok(command) = command_rx.try_recv() {
                    channel.command(command, now());
                }
                // 逻辑步边界唤醒：渲染端完全不参与。
                let wait = channel.next_wait(now()).unwrap_or(Duration::from_millis(1));
                std::thread::park_timeout(wait);
                if let Some(hud) = channel.tick(now(), true) {
                    live_step.store(hud.words()[46], Ordering::Release);
                }
            }
            // `SimChannel` 独占 `Session`，而 `Session` 不是 `Send`：它只能在本线程里存在，
            // 所以停机检查也在这里做。
            channel.session.as_ref().map_or(0, Session::pending_touches)
        })
    };

    // 渲染端先取一份（等模拟线程产出首帧），然后真实停摆 200 ms，期间触摸持续涌入。
    let mut drawn = None;
    for _ in 0..400 {
        if consumer.refresh(&mut drawn) && drawn.is_some() {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    let before_step = Harness::step_of(drawn.as_ref().expect("首帧"));
    let mut sent = 0u64;
    for tick in 0..10 {
        for pointer in 0..8 {
            touch_tx
                .send(RawTouch {
                    pointer: pointer % 4,
                    action: TouchAction::Move,
                    x: 384.0,
                    y: 1098.0,
                    event_time_ns: i64::try_from(started.elapsed().as_nanos()).unwrap(),
                })
                .unwrap();
            sent += 1;
        }
        if tick == 4 {
            // 停摆的中点：换一次用户音频偏移，验证控制命令也不被渲染端拖住。
            command_tx.send(SimCommand::SetAudioOffsetMs(25)).unwrap();
        }
        std::thread::sleep(Duration::from_millis(20));
    }

    // 停摆结束时模拟已经自己走过了十几个逻辑步。
    let live = live_step.load(Ordering::Acquire);
    assert!(
        live > before_step + 5,
        "200 ms 的真实停摆里模拟必须继续推进（{before_step} → {live}）"
    );
    assert_eq!(
        drained.load(Ordering::Acquire),
        sent,
        "触摸必须一直由模拟线程独立消化"
    );
    // 恢复的第一帧：信箱里挂着的是停摆刚开始时那一份，必须丢弃而不是先画它一遍。
    assert!(
        !consumer.refresh(&mut drawn),
        "恢复后的第一份可绘制快照不能是 200 ms 前的旧帧"
    );
    assert_eq!(
        Harness::step_of(drawn.as_ref().expect("丢弃不替换上一帧")),
        before_step
    );
    // 丢弃触发了唤醒，模拟线程立刻按当前时刻补一份；等它产出后读端拿到的就是当前画面。
    let mut recovered = None;
    for _ in 0..200 {
        if consumer.refresh(&mut drawn) {
            recovered = Some(Harness::step_of(drawn.as_ref().expect("已更新")));
            break;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    let recovered = recovered.expect("丢弃后模拟端必须补出新的一份");
    let live = i64::from(live_step.load(Ordering::Acquire));
    assert!(
        i64::from(recovered) + 1 >= live,
        "恢复后的第一份必须是当前时刻，而不是停摆时的旧帧（{recovered} 对 {live}）"
    );
    assert_eq!(
        drawn.as_ref().expect("已更新").phase,
        Phase::Playing,
        "恢复后的画面仍在游玩中"
    );
    // 恢复渲染后，每帧都能拿到贴近当前时刻的画面：没有新快照时沿用上一份（画面不倒退），
    // 有新快照时必须前进。
    let mut latest = recovered;
    let mut advanced = 0;
    for _ in 0..8 {
        std::thread::sleep(Duration::from_millis(8));
        if consumer.refresh(&mut drawn) {
            let step = Harness::step_of(drawn.as_ref().expect("已更新"));
            assert!(step >= latest, "画面绝不倒退");
            if step > latest {
                advanced += 1;
                latest = step;
            }
        }
    }
    assert!(advanced > 0, "恢复后必须持续拿到新画面");
    let live = i64::from(live_step.load(Ordering::Acquire));
    assert!(
        i64::from(latest) + 4 >= live,
        "恢复后拿到的必须是当前时刻的画面（{latest} 对 {live}）"
    );

    stop.store(true, Ordering::Release);
    let pending = sim.join().expect("模拟线程");
    assert_eq!(pending, 0, "退出时不应还留着没被逻辑步消费的触摸");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn synthetic_fixture_still_loads_into_a_ready_session() {
    let harness = Harness::new("synthetic", SYNTHETIC, true);
    assert_eq!(harness.phase(), Some(Phase::Ready));
    assert!(harness.channel.next_wait(0).is_none(), "Ready 没有定时任务");
}

// --- 显示刷新率回归：同一颗下落中的 note 必须每次显示刷新都推进坐标 -------------------

/// 一颗快速匀速下落的 note：到达在 30 s（1800 步），飞行 100 步（1667 ms）。
///
/// 每步位移约 8 px，比 fraction=0 采样时的整像素取整误差（≤ 0.5 px）大一个数量级，所以
/// 「每两帧才动一次」的台阶与取整误差能明确区分。
fn falling_note() -> String {
    let notes = vec![note_with_flytime(0, 30_000, 1_667)];
    serde_json::json!({
        "header": 1179009618,
        "type": 20,
        "startbpm": 120.0,
        "length": 6000,
        "numnotes": notes.len(),
        "numbpmchanges": 0,
        "numgeneratednotes": notes.len(),
        "numsopoints": 0,
        "notes": notes,
        "bpmchanges": [],
        "sopoints": []
    })
    .to_string()
}

/// 渲染端某一帧显示刷新上读到的 note 坐标。
#[derive(Clone, Copy, Debug)]
struct DisplaySample {
    /// 该帧 VSync 相对起点的纳秒。
    vsync_ns: u128,
    /// 帧里 note 0 的 y；`None` 表示这一帧没有可画画面。
    y: Option<f32>,
    /// drawable 帧对应的场景采样时刻（`Scene::time_s`）。
    time_s: f64,
}

/// 在一条虚拟时钟上同时驱动两条**真实循环**：`rb-sim` 按 `next_wait` 给出的每个唤醒时刻
/// `tick`，`rb-render` 在每个显示 VSync 取最新快照。`refresh` 丢弃过期快照时顺手叫醒模拟端
/// （真机上就是 `wake_sim`），所以这段驱动与两条线程的分工一致，只是时间可控、可复现。
fn drive_display(harness: &mut Harness, refresh_hz: u32, frames: usize) -> Vec<DisplaySample> {
    drive_display_with_skip(harness, refresh_hz, frames, None)
}

fn drive_display_with_skip(
    harness: &mut Harness,
    refresh_hz: u32,
    frames: usize,
    skip_after: Option<usize>,
) -> Vec<DisplaySample> {
    let mut pacer = crate::pacer::Pacer::default();
    let period = 1_000_000_000u128 / u128::from(refresh_hz);
    let arrival = u128::try_from(harness.arrival_ns(0)).unwrap();
    // 到达前 1.1 s：飞行（1.667 s）过了 1/3，从这儿量 0.5 s 都在飞行中段。
    let start = arrival - 1_100_000_000;
    let mut now = start;
    harness.channel.tick(now, true);
    let mut drawn = None;
    let mut out = Vec::with_capacity(frames);
    let mut vsync = start;
    // 多跑一帧预热：只有 VSync 上登记了采样目标之后，模拟端才会按显示时刻采样。之前那份是
    // 起播瞬间按逻辑步边界采的，比第一帧 VSync 早一步，不能算进统计。
    for frame in 0..=frames {
        vsync += period;
        // 模拟线程：把 [now, vsync) 内的每个唤醒时刻都跑一遍。`looper_timeout` 会把唤醒时刻
        // 向上取整到毫秒，所以这里也照它算，采样唤醒的迟到与真机一致。
        loop {
            let wait = harness
                .channel
                .next_wait(now)
                .unwrap_or(Duration::from_millis(1));
            let wake = now + looper_timeout(wait).as_nanos();
            if wake >= vsync {
                break;
            }
            now = wake;
            harness.channel.tick(now, true);
        }
        // 与渲染端一致：即使本次不画也先消费，登记下一帧后才唤醒模拟端。
        let current_frame = harness.consumer.refresh(&mut drawn);
        harness.consumer.request_sample((vsync + period) as i64);
        now = vsync;
        harness.channel.tick(now, true);
        if !current_frame || pacer.begin().is_none() {
            continue;
        }
        let scene = drawn.as_ref().and_then(|snapshot| snapshot.scene.as_ref());
        let time_s = scene.map_or(0.0, |scene| scene.time_s);
        let y = scene.and_then(|scene| {
            scene
                .notes
                .iter()
                .find(|note| note.index == 0)
                .map(|note| note.y)
        });
        let work = if skip_after == Some(frame) {
            period + 1
        } else {
            period / 5
        };
        pacer.finish(vsync, period, work, 0);
        if frame > 0 {
            out.push(DisplaySample {
                vsync_ns: vsync - start,
                y,
                time_s,
            });
        }
    }
    out
}

/// 逐帧坐标与有效更新率统计。
#[test]
fn skipped_refresh_does_not_delay_the_next_visible_note() {
    let run = |skip: Option<usize>| {
        let mut harness = Harness::new(
            if skip.is_some() { "skip120" } else { "base120" },
            &falling_note(),
            true,
        );
        harness.channel.command(SimCommand::Play, 0);
        drive_display_with_skip(&mut harness, 120, 36, skip)
    };
    let reference = run(None);
    let skipped = run(Some(14));
    assert_eq!(skipped.len() + 1, reference.len());
    for sample in skipped.iter().skip(14) {
        let baseline = reference
            .iter()
            .find(|x| x.vsync_ns == sample.vsync_ns)
            .unwrap();
        assert!(
            (sample.y.unwrap() - baseline.y.unwrap()).abs() < 0.25,
            "跳帧后拖尾: {} ns, {:?} vs {:?}",
            sample.vsync_ns,
            sample.y,
            baseline.y
        );
    }
}

struct MotionStats {
    /// 有坐标的帧数。
    drawable: usize,
    /// 位置相对上一帧推进了「有意义的一步」的帧数。
    moved: usize,
    /// 首末总位移（像素）。
    total: f32,
    /// 相邻两帧位移的最小/最大值（像素），只看有坐标且相邻的帧。
    min_step: f32,
    max_step: f32,
}

impl MotionStats {
    fn measure(samples: &[DisplaySample]) -> Self {
        let ys: Vec<f32> = samples.iter().filter_map(|sample| sample.y).collect();
        let deltas: Vec<f32> = ys
            .windows(2)
            .map(|pair| (pair[1] - pair[0]).abs())
            .collect();
        let total = ys.last().copied().unwrap_or(0.0) - ys.first().copied().unwrap_or(0.0);
        let average = if deltas.is_empty() {
            0.0
        } else {
            total.abs() / deltas.len() as f32
        };
        // 「有意义的推进」= 至少走掉平均单帧位移的 1/4；整像素取整（≤ 0.5 px）和凑数的
        // 微小抖动都低于这个门限，所以它数的是真实运动而不是「坐标字符串变了」。
        let floor = average * 0.25;
        Self {
            drawable: ys.len(),
            moved: deltas.iter().filter(|delta| **delta >= floor).count(),
            total,
            min_step: deltas.iter().copied().fold(f32::INFINITY, f32::min),
            max_step: deltas.iter().copied().fold(0.0, f32::max),
        }
        .finite()
    }

    fn finite(mut self) -> Self {
        if !self.min_step.is_finite() {
            self.min_step = 0.0;
        }
        self
    }

    /// 有效更新率：推进了有意义一步的帧占可比较帧的比例。
    fn update_rate(&self) -> f64 {
        let comparable = self.drawable.saturating_sub(1);
        if comparable == 0 {
            0.0
        } else {
            self.moved as f64 / comparable as f64
        }
    }

    /// 平均每帧位移。
    fn average_step(&self) -> f32 {
        let comparable = self.drawable.saturating_sub(1);
        if comparable == 0 {
            0.0
        } else {
            self.total.abs() / comparable as f32
        }
    }
}

/// 同一段真实时间、同一颗 note，在 60/90/120 Hz 下逐帧采样。
///
/// 要求（任何一条不过都是「锁帧」或「假平滑」）：
/// 1. 每次刷新都要推进坐标（有效更新率 ≥ 0.95，不是每两帧才动一次）；
/// 2. 相邻帧位移接近「速度 × 刷新间隔」：最大值不得达到两帧并一帧的程度（120 Hz 下是
///    整个 60 Hz 步的位移），最小值不得是凑数的微小抖动；
/// 3. 同一时长内的总位移与刷新率无关（渲染不能因为刷新率高就少走）。
#[test]
fn a_moving_note_advances_on_every_display_refresh() {
    // 先把三条刷新率都量完并打印（失败也要留下完整数据），再统一断言。
    let mut measured = Vec::new();
    for hz in [60u32, 90, 120] {
        let mut harness = Harness::new(&format!("display{hz}"), &falling_note(), true);
        harness.channel.command(SimCommand::Play, 0);
        let frames = hz as usize / 2;
        let samples = drive_display(&mut harness, hz, frames);
        let stats = MotionStats::measure(&samples);
        println!(
            "--- {hz} Hz: {} 帧, 可画 {} 帧, 有效更新 {}/{} = {:.2}, 每帧位移 {:.2}..{:.2} px (平均 {:.2}), 总位移 {:.2} px",
            samples.len(),
            stats.drawable,
            stats.moved,
            stats.drawable.saturating_sub(1),
            stats.update_rate(),
            stats.min_step,
            stats.max_step,
            stats.average_step(),
            stats.total
        );
        for sample in samples.iter().take(12) {
            println!(
                "    t={:>7.3} ms  y={:>9}  time_s={:.6}",
                sample.vsync_ns as f64 / 1e6,
                sample
                    .y
                    .map_or_else(|| "none".to_owned(), |y| format!("{y:.3}")),
                sample.time_s
            );
        }
        measured.push((hz, samples.len(), stats));
    }
    // 每条刷新率量到的是 `帧数 - 1` 个刷新间隔，间隔长度不同但折算成「像素/秒」必须一致：
    // 同一颗 note 的真实速度不随显示刷新率变化。
    let px_per_second = |hz: u32, frames: usize, total: f32| -> f32 {
        let span_s = frames.saturating_sub(1) as f32 * (1.0 / f64::from(hz) as f32);
        total.abs() / span_s
    };
    let base = px_per_second(measured[0].0, measured[0].1, measured[0].2.total);
    for (hz, frames, stats) in &measured {
        assert_eq!(stats.drawable, *frames, "{hz} Hz：每一帧都应该有可画画面");
        let average = stats.average_step();
        assert!(average > 1.0, "{hz} Hz：窗口里必须有真实位移");
        assert!(
            stats.update_rate() >= 0.95,
            "{hz} Hz：有效更新率只有 {:.2}，note 每两帧才动一次（锁在 60 Hz）",
            stats.update_rate()
        );
        // 90 Hz 与 60 Hz 逻辑步交错时单帧位移在 1/3..2/3 步之间摆，120 Hz 是半步，60 Hz 是整步；
        // 两帧并一帧就会顶到 2 倍平均位移。
        assert!(
            stats.max_step <= average * 1.6,
            "{hz} Hz：最大单帧位移 {:.2} px 超过平均 {:.2} px 的 1.6 倍，像是两个逻辑步并到了一帧",
            stats.max_step,
            average
        );
        assert!(
            stats.min_step >= average * 0.35,
            "{hz} Hz：最小单帧位移 {:.2} px 不到平均 {:.2} px 的 0.35 倍，像是靠微小抖动凑数",
            stats.min_step,
            average
        );
        // 折算成速度必须一致：渲染不能因为刷新率高就少走，也不能靠凑数抖动凑出「在动」。
        let speed = px_per_second(*hz, *frames, stats.total);
        let error = (speed - base).abs() / base;
        assert!(
            error < 0.005,
            "{hz} Hz 折算速度 {speed:.1} px/s 与 60 Hz 的 {base:.1} px/s 差 {:.2}%，同一颗 note 的速度必须一致",
            error * 100.0
        );
    }
}

/// 一次游玩里的触摸事件（按下与抬起）：三颗 note 都在到达的准确时刻按下。
fn touch_events(harness: &mut Harness) -> Vec<(u128, RawTouch)> {
    let mut events = Vec::new();
    for index in 0..3 {
        let (x, y) = harness
            .channel
            .session
            .as_ref()
            .expect("会话")
            .target_point(index)
            .expect("判定点");
        let arrival = u128::try_from(harness.arrival_ns(index)).unwrap();
        for (at, action, x, y) in [
            (arrival, TouchAction::Down, x as f32, y as f32),
            (arrival + 4_000_000, TouchAction::Up, 0.0, 0.0),
        ] {
            events.push((
                at,
                RawTouch {
                    pointer: 1,
                    action,
                    x,
                    y,
                    event_time_ns: i64::try_from(at).unwrap(),
                },
            ));
        }
    }
    events
}

/// 把两条循环跑到 `end_ns`：模拟端按 `next_wait` 醒，显示端（`refresh_hz` 为 `Some` 时）
/// 在每个 VSync 登记下一帧的采样目标并取走快照。返回结束时的 HUD 帧字。
fn play_through(
    harness: &mut Harness,
    refresh_hz: Option<u32>,
    end_ns: u128,
    events: &[(u128, RawTouch)],
) -> Vec<i32> {
    let period = refresh_hz.map(|hz| 1_000_000_000u128 / u128::from(hz));
    let mut now = 0u128;
    let mut next_event = 0;
    let mut drawn = None;
    let mut vsync = 0u128;
    let mut hud = None;
    while now < end_ns {
        if let Some(period) = period {
            while vsync + period <= now {
                vsync += period;
                harness.consumer.request_sample((vsync + period) as i64);
                let _ = harness.consumer.refresh(&mut drawn);
            }
        }
        let wait = harness
            .channel
            .next_wait(now)
            .unwrap_or(Duration::from_millis(1));
        let mut next = now + looper_timeout(wait).as_nanos().max(1);
        // 触摸走专用通道并立刻唤醒模拟端：事件在它的准确时刻送达，不等下一次定时唤醒。
        if let Some((at, _)) = events.get(next_event) {
            next = next.min(*at);
        }
        now = next.min(end_ns);
        while next_event < events.len() && events[next_event].0 <= now {
            harness.channel.push_touch(events[next_event].1);
            next_event += 1;
        }
        hud = harness.channel.tick(now, true);
    }
    hud.expect("HUD 帧").words().to_vec()
}

/// 显示采样只动画面取样：同一份触摸输入，在 120 Hz 显示采样路径下与完全没有显示采样时，
/// 判定、连击、分数与 HUD 的每个字都必须逐位相同（音频时钟、判定步与回放不受影响）。
#[test]
fn display_sampling_changes_only_the_sampled_geometry() {
    let chart = three_notes();
    let run = |tag: &str, hz: Option<u32>| -> Vec<i32> {
        let mut harness = Harness::new(tag, &chart, false);
        harness.channel.command(SimCommand::Play, 0);
        let events = touch_events(&mut harness);
        let end = u128::try_from(harness.arrival_ns(2)).unwrap() + 100_000_000;
        let words = play_through(&mut harness, hz, end, &events);
        assert_eq!(
            harness.pending_touches(),
            0,
            "{tag}：触摸必须被逻辑步消费完"
        );
        words
    };
    let plain = run("nosample", None);
    let sampled = run("sampled120", Some(120));
    assert_eq!(
        plain,
        sampled,
        "120 Hz 显示采样不得改变判定、分数或 HUD（差异位：{:?}）",
        plain
            .iter()
            .zip(&sampled)
            .enumerate()
            .filter(|(_, (a, b))| a != b)
            .map(|(index, (a, b))| (index, *a, *b))
            .collect::<Vec<_>>()
    );
    // 三次准点触摸都判成 JUST：这条时间线上确实有判定发生，逐位相同才有意义。
    assert_eq!(sampled[16], 3, "三颗 note 都该判成 JUST");
}

/// 渲染端停摆（一次都不取快照）时，显示采样唤醒也不能产出积压场景；暂停后连唤醒都不再有。
#[test]
fn display_sampling_never_queues_scenes_while_the_render_is_stalled() {
    let mut harness = Harness::new("samplestall", &three_notes(), true);
    harness.channel.command(SimCommand::Play, 0);
    let period = 1_000_000_000u128 / 120;
    let arrival = u128::try_from(harness.arrival_ns(0)).unwrap();
    let mut now = arrival - 500_000_000;
    harness.channel.tick(now, true);
    // 首份留在信箱里没人取，此后 120 Hz 显示端只登记采样目标、从不取快照。
    // latest 会取走首帧。这里从写端观察，不消耗被测的待取快照。
    assert!(harness.channel.snapshots.pending(), "停摆前必须有待取首帧");
    let first_step = harness.channel.snapshots.logical_step();
    for _ in 0..40 {
        let vsync = now + period;
        harness.consumer.request_sample((vsync + period) as i64);
        while now < vsync {
            let wait = harness
                .channel
                .next_wait(now)
                .unwrap_or(Duration::from_millis(1));
            now = (now + looper_timeout(wait).as_nanos().max(1)).min(vsync);
            harness.channel.tick(now, true);
        }
    }
    // 40 个显示刷新、十几个逻辑步过去，信箱里仍然只有一份、而且是最早那一步的那份。
    assert!(harness.channel.snapshots.pending(), "信箱里只挂着一份");
    let stuck = harness.consumer.latest().expect("还是那一份");
    assert_eq!(stuck.step, first_step, "停摆期间不产出中间场景");
    assert!(
        harness.channel.snapshots.logical_step() > first_step + 5,
        "逻辑步照常推进"
    );
    // 暂停后不再有定时唤醒（显示采样唤醒也跟着停），也就不会继续产出。
    harness.channel.command(SimCommand::Pause, now);
    harness.channel.tick(now, true);
    assert!(
        harness.channel.next_wait(now).is_none(),
        "暂停后不该再有显示采样唤醒"
    );
    // 换局回 Ready：同样没有定时唤醒。
    let reload = load_command(&harness.dir, 2, false);
    harness.channel.command(reload, 0);
    harness.channel.tick(now, true);
    assert_eq!(harness.phase(), Some(Phase::Ready));
    assert!(
        harness.channel.next_wait(now).is_none(),
        "Ready 没有定时唤醒"
    );
}
