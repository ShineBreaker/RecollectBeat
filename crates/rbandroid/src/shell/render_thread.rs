//! `rb-render` 线程：只画最新一份快照。
//!
//! 它独占 presenter（surface + renderer），从不等模拟端：每次显示刷新都取走信箱里最新的
//! 快照，没有新的一份时复用上一份（120 Hz 显示器上一份画两帧）；快照没被取走时模拟端不会
//! 再产出一份场景。时钟、判定、发声都在 `rb-sim`，渲染卡多久都不影响它们。

use super::presenter::{CardAnimation, CardWindow, Presenter};
use super::*;
use crate::pacer::Pacer;
use crate::snapshots::{Consumer, SessionView, SimSnapshot};

use crate::adpf::DisplayBudget;

pub(super) fn run(
    rx: Receiver<Command>,
    mut snapshots: Consumer<SimSnapshot>,
    feedback: Arc<RenderFeedback>,
    looper: ThreadLooper,
) {
    // SAFETY: called on a thread that owns a looper; the instance lives for the process.
    let choreographer = unsafe { AChoreographer_getInstance() };
    if choreographer.is_null() {
        // Unreachable on minSdk 31 (API 24+); surfaced rather than unwrapped.
        error!("AChoreographer_getInstance returned null; frames will not be paced");
    }

    let monotonic = SystemMonotonic;
    let telemetry = &crate::telemetry::TELEMETRY;
    let mut presenter: Option<Presenter> = None;
    let mut card: Option<(i64, Presenter)> = None;
    let mut plates = std::collections::BTreeMap::<i64, CardWindow>::new();
    let mut result_windows: [Option<(i64, NativeWindow)>; RESULT_SURFACES] =
        std::array::from_fn(|_| None);
    // 跳帧与降级状态机；`begin` 决定这一帧跳不跳，`finish` 回收帧耗时。
    let mut pacer = Pacer::default();
    // 最近一次取到的快照；渲染帧比逻辑步快时复用它。
    let mut drawn: Option<SimSnapshot> = None;
    // 已经应用到 presenter 的会话身份；`None` 表示新建的 presenter 还没同步过。
    let mut applied_view: Option<SessionView> = None;
    // 已经为它同步过延后资产的装载流水号。
    let mut synced_serial = u64::MAX;
    let mut budget = DisplayBudget::new(choreographer);
    loop {
        match presenter.as_mut().or_else(|| card.as_mut().map(|(_, p)| p)) {
            Some(current) => {
                if !choreographer.is_null() {
                    current.post_frame(choreographer);
                }
                // vsync normally wakes us; the timeout is a watchdog for displays going away.
                if let Err(error) = looper.poll_once_timeout(Duration::from_millis(250)) {
                    error!("render looper failed: {error}");
                    return;
                }
            }
            // Nothing to present: sleep until the shell sends a command.
            None => {
                if let Err(error) = looper.poll_once() {
                    error!("render looper failed: {error}");
                    return;
                }
            }
        }

        // 只有视觉选项变化需要在没有 vsync 时也重绘（暂停/READY 改设置）。
        let mut visual_dirty = false;
        loop {
            match rx.try_recv() {
                Ok(Command::SetSurface(Some(window))) => {
                    // The field's animation atlases can take more than 130 MiB of GPU memory.
                    // Release the previous presenter's device before uploading the replacement.
                    drop(presenter.take());
                    applied_view = None;
                    pacer.reset();
                    presenter = match Presenter::new(window) {
                        Ok(mut current) => {
                            if let Some(phase) = deferred_phase(drawn.as_ref().map(|s| s.phase)) {
                                info!(
                                    "field assets deferred during surface recreation while session is {phase:?}"
                                );
                            } else {
                                install_skin(&mut current);
                                if let Some(source) =
                                    ANIMATIONS.lock().ok().and_then(|guard| guard.clone())
                                {
                                    let generation = ANIMATIONS_GENERATION.load(Ordering::Acquire);
                                    current.install_animation_assets(&source, generation);
                                }
                            }
                            install_visual_config(&mut current);
                            for (i, entry) in result_windows.iter().enumerate() {
                                current.set_result_surface(i, entry.as_ref().map(|(_, w)| w));
                            }
                            let (width, height) = current.size();
                            publish_surface_size(width, height);
                            Some(current)
                        }
                        Err(message) => {
                            error!("presenter failed: {message}");
                            None
                        }
                    };
                }
                Ok(Command::SetSurfaceSize(width, height)) => {
                    if let Some(current) = presenter.as_mut() {
                        current.set_surface_size(width, height);
                    }
                    // 触摸反投影用同一个尺寸，走原子量交接给模拟线程。
                    publish_surface_size(width.max(1), height.max(1));
                }
                Ok(Command::SetCardSurface {
                    id,
                    slot: -1,
                    window,
                    ..
                }) => {
                    if let Some(window) = window {
                        drop(card.take());
                        let source = ANIMATIONS.lock().ok().and_then(|guard| guard.clone());
                        match Presenter::new(window).and_then(|mut p| {
                            p.renderer.enable_transparent_surface()?;
                            if let Some(source) = source {
                                if let Err(e) = install_card_animations(&mut p.renderer, &source) {
                                    error!("selection animation rejected: {e}");
                                }
                            }
                            Ok(p)
                        }) {
                            Ok(p) => card = Some((id, p)),
                            Err(e) => {
                                error!("menu renderer: {e}");
                                card = None;
                            }
                        }
                    } else if card.as_ref().is_some_and(|(active, _)| *active == id) {
                        card = None;
                    } else {
                        continue;
                    }
                    for plate in plates.values_mut() {
                        plate.reset();
                    }
                }
                Ok(Command::SetCardSurface {
                    id,
                    slot,
                    playing,
                    window,
                    origin,
                }) => {
                    if let Some(window) = window {
                        if let Some(&role) = Role::MENU_MOVIES.get(slot as usize) {
                            plates.insert(
                                id,
                                CardWindow::new(
                                    window,
                                    role,
                                    if playing {
                                        CardAnimation::Playing
                                    } else {
                                        CardAnimation::Still
                                    },
                                    origin,
                                ),
                            );
                        }
                    } else {
                        plates.remove(&id);
                    }
                }
                Ok(Command::SetResultSurface(slot, owner, window)) => {
                    let Some(entry) = result_windows.get_mut(slot) else {
                        continue;
                    };
                    if window.is_none() && !entry.as_ref().is_some_and(|(id, _)| *id == owner) {
                        continue;
                    }
                    *entry = window.map(|w| (owner, w));
                    if let Some(current) = presenter.as_mut() {
                        current.set_result_surface(slot, entry.as_ref().map(|(_, w)| w));
                    }
                }
                Ok(Command::SetSurface(None)) => {
                    if presenter.take().is_some() {
                        info!("surface released");
                    }
                    applied_view = None;
                    // 保留暂停时的场景，重建表面无需再推进模拟。
                }
                // 停止是延后资产的落地边界；会话本身由模拟线程停。
                Ok(Command::Stop) => {
                    if let Some(current) = presenter.as_mut() {
                        current.sync_deferred_assets();
                    }
                }
                Ok(Command::SetObjectScale(scale, base)) => {
                    if let Ok(mut guard) = VISUAL_CONFIG.lock() {
                        guard.object_scale = scale;
                        guard.object_scale_base = base;
                    }
                    if let Some(current) = presenter.as_mut() {
                        current.renderer.set_object_scale(scale, base);
                    }
                }
                Ok(Command::SetCaptionLayout(scale, position)) => {
                    if let Ok(mut guard) = VISUAL_CONFIG.lock() {
                        guard.caption_layout = (scale, position);
                    }
                    if let Some(current) = presenter.as_mut() {
                        current.renderer.set_caption_layout(scale, position);
                    }
                    visual_dirty = true;
                }
                Ok(Command::SetMultiFxClassic(classic)) => {
                    if let Ok(mut guard) = VISUAL_CONFIG.lock() {
                        guard.multi_fx_classic = classic;
                    }
                    if let Some(current) = presenter.as_mut() {
                        current.renderer.set_multi_fx(if classic {
                            MultiFx::Classic
                        } else {
                            MultiFx::Standard
                        });
                    }
                }
                Ok(Command::SetHitStyles(styles)) => {
                    if let Ok(mut guard) = VISUAL_CONFIG.lock() {
                        guard.alternate_hits = styles;
                    }
                    if let Some(current) = presenter.as_mut() {
                        let [lower, upper] = styles;
                        current.renderer.set_hit_styles(
                            if lower {
                                HitStyle::Alternate
                            } else {
                                HitStyle::Standard
                            },
                            if upper {
                                HitStyle::Alternate
                            } else {
                                HitStyle::Standard
                            },
                        );
                    }
                }
                Ok(Command::SetBackgroundStyle(style)) => {
                    if let Ok(mut guard) = VISUAL_CONFIG.lock() {
                        guard.background_style = style;
                    }
                    if let Some(current) = presenter.as_mut() {
                        current.renderer.set_background_style(style);
                    }
                }
                Ok(Command::SetCoverBackground {
                    width,
                    height,
                    pixels,
                }) => {
                    if let Ok(mut guard) = COVER_BACKGROUND.lock() {
                        *guard = if width == 0 || height == 0 || pixels.is_empty() {
                            None
                        } else {
                            Some((width, height, pixels.clone()))
                        };
                    }
                    if let Some(current) = presenter.as_mut() {
                        let result = if width == 0 || height == 0 || pixels.is_empty() {
                            current.renderer.clear_cover_background();
                            Ok(())
                        } else {
                            current
                                .renderer
                                .set_cover_background(width, height, &pixels)
                        };
                        if let Err(message) = result {
                            error!("cover background rejected: {message}");
                        }
                    }
                }
                Ok(Command::SetHudUnderImage {
                    id,
                    width,
                    height,
                    pixels,
                }) => {
                    let valid = width > 0 && height > 0 && !pixels.is_empty();
                    let playing = drawn
                        .as_ref()
                        .is_some_and(|snapshot| snapshot.phase == Phase::Playing);
                    if let Ok(mut guard) = HUD_UNDER.lock() {
                        let cache = guard.get_or_insert_with(HudUnderCache::default);
                        if valid {
                            cache.images.insert(id, (width, height, pixels.clone()));
                        } else {
                            cache.images.remove(&id);
                        }
                    }
                    if let Some(current) = presenter.as_mut() {
                        let result = if valid {
                            current
                                .renderer
                                .set_hud_under_image(id, width, height, &pixels)
                        } else {
                            current.renderer.remove_hud_under_image(id);
                            Ok(())
                        };
                        match result {
                            // Phase 0 baseline: behind-notes HUD images uploaded *during play*
                            // that the renderer accepted. Studio/menu refreshes, Ready-phase
                            // uploads, rejected and presenter-less ones are not play uploads.
                            Ok(()) => {
                                if valid && playing {
                                    telemetry.record_hud_under_upload();
                                }
                            }
                            Err(message) => error!("hud under image rejected: {message}"),
                        }
                    }
                }
                Ok(Command::SetHudUnderQuads(json)) => {
                    if let Ok(mut guard) = HUD_UNDER.lock() {
                        guard.get_or_insert_with(HudUnderCache::default).quads = json.clone();
                    }
                    if let Some(current) = presenter.as_mut() {
                        if let Err(message) = current.renderer.set_hud_under_quads_json(&json) {
                            error!("hud under quads rejected: {message}");
                        }
                    }
                }
                Ok(Command::ClearHudUnder) => {
                    if let Ok(mut guard) = HUD_UNDER.lock() {
                        if let Some(cache) = guard.as_mut() {
                            cache.images.clear();
                            cache.quads.clear();
                        }
                    }
                    if let Some(current) = presenter.as_mut() {
                        current.renderer.clear_hud_under();
                    }
                }
                Ok(Command::SetBackgroundBrightness(brightness)) => {
                    if let Ok(mut guard) = VISUAL_CONFIG.lock() {
                        guard.background_brightness = brightness;
                    }
                    if let Some(current) = presenter.as_mut() {
                        current.renderer.set_background_brightness(brightness);
                    }
                }
                Ok(Command::SetStageOpacity(opacity)) => {
                    if let Ok(mut guard) = VISUAL_CONFIG.lock() {
                        guard.stage_opacity = Some(opacity);
                    }
                    if let Some(current) = presenter.as_mut() {
                        current.renderer.set_stage_opacity(opacity);
                    }
                }
                Ok(Command::SetFrameStyle(style)) => {
                    if let Ok(mut guard) = VISUAL_CONFIG.lock() {
                        guard.frame_style = style;
                    }
                    if let Some(current) = presenter.as_mut() {
                        current.renderer.set_frame_style(style);
                    }
                }
                Ok(Command::SetLaneGuide(enabled)) => {
                    if let Ok(mut guard) = VISUAL_CONFIG.lock() {
                        guard.lane_guide = enabled;
                    }
                    if let Some(current) = presenter.as_mut() {
                        current.renderer.set_lane_guide(if enabled {
                            FeatureState::Enabled
                        } else {
                            FeatureState::Disabled
                        });
                    }
                }
                Ok(Command::SetJudgeAreaOverlay(enabled)) => {
                    if let Ok(mut guard) = VISUAL_CONFIG.lock() {
                        guard.judge_area_overlay = enabled;
                    }
                    if let Some(current) = presenter.as_mut() {
                        current.renderer.set_judge_area_overlay(if enabled {
                            FeatureState::Enabled
                        } else {
                            FeatureState::Disabled
                        });
                    }
                }
                Ok(Command::SetBigbangShake(enabled)) => {
                    // 镜像原子量已由路由写入（模拟线程读它），这里只需在无 vsync 时重绘。
                    set_bigbang_shake(enabled);
                    visual_dirty = true;
                }
                Ok(Command::SetBeam { enabled, color }) => {
                    if let Ok(mut guard) = VISUAL_CONFIG.lock() {
                        guard.beam_enabled = enabled;
                        guard.beam_color = color;
                    }
                    if let Some(current) = presenter.as_mut() {
                        current
                            .renderer
                            .set_beam_color(if enabled { Some(color) } else { None });
                    }
                }
                Ok(Command::SetPerspective(perspective)) => {
                    if let Ok(mut guard) = VISUAL_CONFIG.lock() {
                        guard.perspective = perspective;
                    }
                    if let Some(current) = presenter.as_mut() {
                        current.renderer.set_perspective(perspective);
                    }
                    visual_dirty = true;
                }
                Ok(Command::Animations(asset)) => {
                    visual_dirty = true;
                    let generation = ANIMATIONS_GENERATION.fetch_add(1, Ordering::AcqRel) + 1;
                    if let Ok(mut guard) = ANIMATIONS.lock() {
                        *guard = Some(Arc::clone(&asset));
                    }
                    if let Some(current) = presenter.as_mut() {
                        if let Some(phase) = deferred_phase(drawn.as_ref().map(|s| s.phase)) {
                            info!("animation layers deferred while session is {phase:?}");
                        } else {
                            current.install_animation_assets(&asset, generation);
                        }
                    }
                    if let Some((_, p)) = card.as_mut() {
                        if let Err(e) = install_card_animations(&mut p.renderer, &asset) {
                            error!("selection animation rejected: {e}");
                        }
                        for plate in plates.values_mut() {
                            plate.reset();
                        }
                    }
                }
                Ok(Command::SetBuiltinSkin(source)) => {
                    SKIN_GENERATION.fetch_add(1, Ordering::AcqRel);
                    info!(
                        "built-in skin source received: {}x{}, {} compressed bytes",
                        source.width,
                        source.height,
                        source.png.len()
                    );
                    if let Ok(mut guard) = BUILTIN_SKIN.lock() {
                        *guard = Some(Arc::new(*source));
                    }
                    if let Some(current) = presenter.as_mut() {
                        if let Some(phase) = deferred_phase(drawn.as_ref().map(|s| s.phase)) {
                            info!("built-in skin atlas deferred while session is {phase:?}");
                        } else {
                            install_skin(current);
                            // No continuous scene needed: the skin shows at the next frame.
                            current.render(None, RenderOpponentVisibility::Hidden);
                        }
                    }
                }
                Ok(Command::SetSkin(source)) => {
                    SKIN_GENERATION.fetch_add(1, Ordering::AcqRel);
                    info!(
                        "skin source received: {}x{}, {} compressed bytes",
                        source.width,
                        source.height,
                        source.png.len()
                    );
                    if let Ok(mut guard) = SKIN.lock() {
                        *guard = Some(Arc::new(*source));
                    }
                    if let Some(current) = presenter.as_mut() {
                        if let Some(phase) = deferred_phase(drawn.as_ref().map(|s| s.phase)) {
                            info!("skin atlas deferred while session is {phase:?}");
                        } else {
                            install_skin(current);
                            current.render(None, RenderOpponentVisibility::Hidden);
                        }
                    }
                }
                Ok(Command::ClearImportedSkin) => {
                    SKIN_GENERATION.fetch_add(1, Ordering::AcqRel);
                    if let Ok(mut guard) = SKIN.lock() {
                        *guard = None;
                    }
                    if let Some(current) = presenter.as_mut() {
                        if let Some(phase) = deferred_phase(drawn.as_ref().map(|s| s.phase)) {
                            info!("clear imported skin deferred while session is {phase:?}");
                        } else {
                            install_skin(current);
                            current.render(None, RenderOpponentVisibility::Hidden);
                        }
                    }
                }
                Ok(Command::DebugDump(reply)) => {
                    // 只答渲染端这一段；会话部分由 `shell::debug_json` 向模拟线程另取一份。
                    let renderer_json = presenter.as_ref().map_or_else(
                        || "null".to_owned(),
                        |current| {
                            let (width, height) = current.size();
                            serde_json::json!({
                                "backend": current.renderer.backend(),
                                "surface_format": current.renderer.surface_format(),
                                "surface_size": [width, height],
                                "diagnostics": serde_json::from_str::<serde_json::Value>(
                                    &current.renderer.diagnostics_json(),
                                )
                                .unwrap_or(serde_json::Value::Null),
                            })
                            .to_string()
                        },
                    );
                    if reply.send(renderer_json).is_err() {
                        warn!("debug snapshot receiver was dropped");
                    }
                }
                // 触摸、会话、传输控制与 RunReport 都由模拟线程接收，不会到这里。
                Ok(Command::Touch(_))
                | Ok(Command::LoadSong(_))
                | Ok(Command::Play)
                | Ok(Command::Pause)
                | Ok(Command::Resume)
                | Ok(Command::SkipResultEntrance)
                | Ok(Command::SetAudioOffsetMs(_))
                | Ok(Command::SetSfxConfig(_))
                | Ok(Command::SetRivalSfx(_))
                | Ok(Command::RunReport(..)) => {
                    // 路由不该把这些送到渲染线程；真到了这里就是一条丢弃的错误，不崩溃。
                    warn!("session command reached the render thread; dropped");
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    info!("shell dropped; render thread exits");
                    return;
                }
            }
        }

        // 出帧：vsync 回调到了，或者视觉选项变了需要在暂停/READY 时立刻重绘。
        let vsync_time = u128::try_from(FRAME_TIME_NS.swap(-1, Ordering::Relaxed)).ok();
        if vsync_time.is_none() && !visual_dirty {
            continue;
        }
        if vsync_time.is_some() {
            // vsync 到了：清掉 posted，下一次循环才有资格排队新的回调（跳帧也一样）。
            if let Some(current) = presenter.as_mut() {
                current.posted = false;
            }
            if let Some((_, p)) = card.as_mut() {
                p.posted = false;
            }
        }
        let now = monotonic.now_ns();
        let period = DisplayBudget::period();
        let vsync = vsync_time.unwrap_or(now);
        let playing =
            presenter.is_some() && drawn.as_ref().is_some_and(|s| s.phase == Phase::Playing);
        let mut quality = 0;
        if playing && vsync_time.is_some() && !visual_dirty {
            let Some(level) = pacer.begin(vsync, now, period) else {
                continue;
            };
            quality = level;
        }
        if !snapshots.refresh(&mut drawn) {
            wake_sim();
            continue;
        }
        let render_started = std::time::Instant::now();
        let mut wall_ns = 0u128;

        if let Some(current) = presenter.as_mut() {
            if let Some(snapshot) = drawn.as_ref() {
                // 换装载或重建 presenter 后重新同步会话身份与延后资产。
                if applied_view != Some(snapshot.view) {
                    applied_view = Some(snapshot.view);
                    current.apply_session_view(snapshot.view);
                }
                if snapshot.serial != synced_serial {
                    synced_serial = snapshot.serial;
                    pacer.reset();
                    current.sync_deferred_assets();
                }
                let shows_opponent = snapshot.view.shows_opponent;
                let opponent = if shows_opponent {
                    RenderOpponentVisibility::Shown
                } else {
                    RenderOpponentVisibility::Hidden
                };
                let scene = snapshot.scene.as_ref();
                let difficulty = scene.map_or(rbviewer_core::Difficulty::Basic, |s| s.difficulty);
                if snapshot.phase != Phase::Playing {
                    quality = 0;
                }
                current.renderer.set_quality_level(quality);
                if let Some(mut hud) = snapshot.hud {
                    if quality >= 2 {
                        hud = hud.with_shake(0.0, 0.0);
                    }
                    current.renderer.set_gameplay_hud(&hud);
                }
                let presented = current.render(scene, opponent);
                wall_ns = render_started.elapsed().as_nanos();
                if presented && snapshot.phase == Phase::Playing {
                    telemetry.record_render_wall_ms(wall_ns as f64 / 1e6);
                    telemetry
                        .record_render_acquire_ms(current.renderer.last_acquire_ns() as f64 / 1e6);
                    telemetry.record_frame();
                }
                // 结算插画与入场动画：按快照里的结算时间线逐槽推进。
                let mut available = [false; ENTRANCE];
                let mut entrance_frames = 0;
                if let Some(result) = snapshot.result {
                    let (title, entrance) = if result.clear {
                        (Role::ResultClearTitle, Role::ResultClearEntrance)
                    } else {
                        (Role::ResultFailedTitle, Role::ResultFailedEntrance)
                    };
                    let roles = [
                        Role::RESULT_RANKS[result.rank],
                        Role::NewRecord,
                        title,
                        Role::RESULT_RANKS[result.opponent_rank],
                        entrance,
                        Role::ResultDifficultyLight,
                    ];
                    for (slot, role) in roles.into_iter().enumerate() {
                        if current.movie_failed[slot] || !current.renderer.has_animation(role) {
                            continue;
                        }
                        let frame = if slot == ENTRANCE {
                            entrance_frames = current.renderer.animation_frames(role);
                            result.entrance_tick
                        } else {
                            result.tick
                        };
                        if let Some((movie, window)) = current.movies[slot].as_mut() {
                            if let Err(e) = movie.present(
                                &current.renderer,
                                role,
                                frame,
                                window.width().max(1) as u32,
                                window.height().max(1) as u32,
                                difficulty,
                            ) {
                                error!("result movie {slot}: {e}");
                                current.movie_failed[slot] = true;
                                current.movies[slot] = None;
                                if slot == ENTRANCE {
                                    entrance_frames = 0;
                                }
                                continue;
                            }
                        }
                        if let Some(flag) = available.get_mut(slot) {
                            *flag = true;
                        }
                    }
                }
                // 插画可用位与入场帧数回传给模拟端：`state_json` 与入场 tick 都要用。
                feedback.set(available, entrance_frames);
            } else {
                current.render(None, RenderOpponentVisibility::Hidden);
                wall_ns = render_started.elapsed().as_nanos();
            }
        }
        if let Some((_, p)) = card.as_mut() {
            plates.retain(|_, plate| match plate.present(p, vsync) {
                Ok(()) => true,
                Err(e) => {
                    error!("menu movie: {e}");
                    false
                }
            });
        }
        let acquire_ns = presenter
            .as_ref()
            .map_or(0, |current| current.renderer.last_acquire_ns());
        if playing {
            pacer.finish(now, period, wall_ns, u128::from(acquire_ns));
            if let Some(budget) = &mut budget {
                budget.report(wall_ns.saturating_sub(u128::from(acquire_ns)), period);
            }
        }
    }
}
