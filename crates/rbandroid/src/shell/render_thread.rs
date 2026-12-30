use super::presenter::{CardAnimation, CardWindow, Presenter};
use super::*;

pub(super) fn run(rx: Receiver<Command>, state: StateCell, looper: ThreadLooper) {
    // SAFETY: called on a thread that owns a looper; the instance lives for the process.
    let choreographer = unsafe { AChoreographer_getInstance() };
    if choreographer.is_null() {
        // Unreachable on minSdk 31 (API 24+); surfaced rather than unwrapped.
        error!("AChoreographer_getInstance returned null; frames will not be paced");
    }

    let monotonic = SystemMonotonic;
    let telemetry = &crate::telemetry::TELEMETRY;
    let mut presenter: Option<Presenter> = None;
    let mut session: Option<Session> = None;
    // Serial of the load the rendered session belongs to (0: none loaded in this process).
    let mut session_serial = 0u64;
    let mut state_built_at = None;
    let mut motion = Motion::new(None);
    let mut card: Option<(i64, Presenter)> = None;
    let mut plates = std::collections::BTreeMap::<i64, CardWindow>::new();
    let mut result_windows: [Option<(i64, NativeWindow)>; RESULT_SURFACES] =
        std::array::from_fn(|_| None);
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

        let mut touched = false;
        let mut visual_dirty = false;
        let mut hud_dirty = false;
        loop {
            match rx.try_recv() {
                Ok(Command::SetSurface(Some(window))) => {
                    // The field's animation atlases can take more than 130 MiB of GPU memory.
                    // Release the previous presenter's device before uploading the replacement.
                    drop(presenter.take());
                    presenter = match Presenter::new(window) {
                        Ok(mut current) => {
                            if let Some(phase) = deferred_phase(session.as_ref()) {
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
                            Some(current)
                        }
                        Err(message) => {
                            error!("presenter failed: {message}");
                            None
                        }
                    };
                    if let (Some(current), Some(active)) = (presenter.as_mut(), session.as_mut()) {
                        current.attach_session(active);
                    }
                }
                Ok(Command::SetSurfaceSize(width, height)) => {
                    if let Some(current) = presenter.as_mut() {
                        current.set_surface_size(width, height);
                    }
                    if let Some(active) = session.as_mut() {
                        active.set_surface(width, height);
                    }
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
                Ok(Command::SkipResultEntrance) => {
                    if let Some(active) = session.as_mut() {
                        active.skip_result_entrance(monotonic.now_ns());
                    }
                }
                Ok(Command::SetSurface(None)) => {
                    if presenter.take().is_some() {
                        info!("surface released");
                    }
                }
                Ok(Command::LoadSong(load)) => {
                    // Do not leak the outgoing score while the new audio sink opens or if
                    // replay validation fails. Publish the new serial only with its own frame.
                    if let Ok(mut frame) = HUD_FRAME.lock() {
                        *frame = None;
                    }
                    state_built_at = None;
                    hud_dirty = true;
                    let LoadSong {
                        serial,
                        loaded,
                        record_path,
                        other_record,
                        collection_enabled,
                        player_side,
                        hi_speed,
                        gauge_mode,
                        opponent_opacity_percent,
                        autoplay,
                        judge_area_percent,
                        audio_offset_ms,
                        vertical_fall,
                        infinite_just_reflec,
                        opponent_level,
                        opponent_just_reflec,
                        mods,
                        replay_trace,
                        pcm,
                    } = *load;
                    let opponent = if opponent_opacity_percent > 0 || player_side == 2 {
                        crate::session::OpponentVisibility::Shown
                    } else {
                        crate::session::OpponentVisibility::Hidden
                    };
                    let autoplay = if autoplay {
                        AutoPlay::On
                    } else {
                        AutoPlay::Off
                    };
                    // Close the previous output stream before constructing the replacement.
                    // Overlapping AAudio streams can force the new one onto a deep-buffer
                    // legacy route even when both individually request low-latency mode.
                    if let Some(mut active) = session.take() {
                        if let Err(error) = active.stop() {
                            error!("stopping previous session failed: {error}");
                        }
                        drop(active);
                    }
                    if let Some(current) = presenter.as_mut() {
                        current.sync_deferred_assets();
                    }
                    // From here on the snapshots describe this load, whether a session comes
                    // out of it or not: the previous session is already back in Ready.
                    session_serial = serial;
                    let ready_frames = ANIMATIONS
                        .lock()
                        .ok()
                        .and_then(|source| {
                            source.as_ref()?.ready_frames().map(|count| count as i32)
                        })
                        .unwrap_or(rbviewer_core::playback::BUILTIN_READY_FRAMES);
                    let audio_file = loaded
                        .audio_path
                        .as_deref()
                        .map_or_else(|| "none".to_owned(), |path| path.display().to_string());
                    info!("loading song: audio {audio_file}");
                    let summary = serde_json::json!({
                        "ok": true,
                        "title": loaded.summary.title,
                        "artist": loaded.summary.artist,
                        "difficulty": loaded.summary.difficulty,
                        "level": loaded.summary.level,
                        "notes": loaded.summary.notes,
                        "duration_s": loaded.summary.duration_s,
                    });
                    match Session::with_setup_tempo(
                        loaded,
                        session::SessionSetup {
                            player_side,
                            hi_speed,
                            gauge_mode,
                            opponent,
                            opponent_opacity_percent,
                            rival_sfx_enabled: crate::shell::rival_sfx_enabled(),
                            autoplay,
                            judge_area_percent,
                            audio_offset_ms,
                            fall_mode: if vertical_fall {
                                rbviewer_core::FallMode::Vertical
                            } else {
                                rbviewer_core::FallMode::Arcade
                            },
                            infinite_just_reflec,
                            opponent_level,
                            opponent_just_reflec,
                            ready_frames,
                            mods,
                        },
                        |lead, tempo, pitch, muted| {
                            audio::sink_for_with_tempo(pcm, lead, sfx_bank(), tempo, pitch, muted)
                        },
                    ) {
                        Ok(mut fresh) => {
                            let replay =
                                replay_trace.as_ref().map(|trace| fresh.begin_replay(trace));
                            if let Some(Err(message)) = replay {
                                error!("replay rejected: {message}");
                                continue;
                            }
                            if replay_trace.is_none() {
                                fresh.load_collection(
                                    record_path,
                                    other_record.as_deref(),
                                    if collection_enabled {
                                        rbviewer_core::playback::CollectionDisplay::Show
                                    } else {
                                        rbviewer_core::playback::CollectionDisplay::Hide
                                    },
                                );
                            }
                            fresh.set_sfx_config(sfx_config());
                            fresh.set_perspective(
                                VISUAL_CONFIG
                                    .lock()
                                    .map(|guard| guard.perspective)
                                    .unwrap_or_default(),
                            );
                            if let Some(current) = presenter.as_mut() {
                                current.attach_session(&mut fresh);
                            }
                            info!("song loaded: {}", summary);
                            session = Some(fresh);
                        }
                        Err(message) => error!("session failed: {message}"),
                    }
                }
                Ok(Command::Play) => {
                    if let Some(active) = session.as_mut() {
                        if let Err(error) = active.play(monotonic.now_ns()) {
                            error!("play request failed: {error}");
                        }
                        info!("play requested: session {session_serial}");
                    }
                }
                Ok(Command::Pause) => {
                    if let Some(active) = session.as_mut() {
                        active.pause();
                        state_built_at = None;
                        hud_dirty = true;
                    }
                }
                Ok(Command::Resume) => {
                    if let Some(active) = session.as_mut() {
                        active.resume(monotonic.now_ns());
                    }
                }
                Ok(Command::Stop) => {
                    state_built_at = None;
                    hud_dirty = true;
                    if let Some(active) = session.as_mut() {
                        if let Err(error) = active.stop() {
                            error!("stop request failed: {error}");
                        }
                    }
                    if let Some(current) = presenter.as_mut() {
                        current.sync_deferred_assets();
                    }
                }
                Ok(Command::Touch(raw)) => {
                    touched = true;
                    if let Some(active) = session.as_mut() {
                        active.push_touch(raw);
                    }
                }
                Ok(Command::SetAudioOffsetMs(ms)) => {
                    if let Some(active) = session.as_mut() {
                        active.set_user_offset_ms(ms);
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
                    hud_dirty = true;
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
                    let playing = session
                        .as_ref()
                        .is_some_and(|active| active.phase() == Phase::Playing);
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
                    if let Ok(mut guard) = VISUAL_CONFIG.lock() {
                        guard.bigbang_shake = enabled;
                    }
                    hud_dirty = true;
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
                    if let Some(active) = session.as_mut() {
                        active.set_perspective(perspective);
                    }
                    visual_dirty = true;
                }
                Ok(Command::SetSfxConfig(config)) => {
                    if let Ok(mut guard) = SFX_CONFIG.lock() {
                        *guard = config;
                    }
                    if let Some(active) = session.as_mut() {
                        active.set_sfx_config(config);
                    }
                }
                Ok(Command::SetRivalSfx(enabled)) => {
                    crate::shell::RIVAL_SFX_ENABLED.store(enabled, Ordering::Release);
                    if let Some(active) = session.as_mut() {
                        active.set_rival_sfx_enabled(enabled);
                    }
                }
                Ok(Command::Animations(asset)) => {
                    motion = Motion::new(Some(&asset));
                    hud_dirty = true;
                    let generation = ANIMATIONS_GENERATION.fetch_add(1, Ordering::AcqRel) + 1;
                    if let Ok(mut guard) = ANIMATIONS.lock() {
                        *guard = Some(Arc::clone(&asset));
                    }
                    if let Some(current) = presenter.as_mut() {
                        if let Some(phase) = deferred_phase(session.as_ref()) {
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
                        if let Some(phase) = deferred_phase(session.as_ref()) {
                            info!("built-in skin atlas deferred while session is {phase:?}");
                        } else {
                            install_skin(current);
                            current.render(
                                None,
                                if session.as_ref().is_some_and(Session::shows_opponent) {
                                    RenderOpponentVisibility::Shown
                                } else {
                                    RenderOpponentVisibility::Hidden
                                },
                            );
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
                        if let Some(phase) = deferred_phase(session.as_ref()) {
                            info!("skin atlas deferred while session is {phase:?}");
                        } else {
                            install_skin(current);
                            // No continuous scene needed: the skin shows at the next frame.
                            current.render(
                                None,
                                if session.as_ref().is_some_and(Session::shows_opponent) {
                                    RenderOpponentVisibility::Shown
                                } else {
                                    RenderOpponentVisibility::Hidden
                                },
                            );
                        }
                    }
                }
                Ok(Command::ClearImportedSkin) => {
                    SKIN_GENERATION.fetch_add(1, Ordering::AcqRel);
                    if let Ok(mut guard) = SKIN.lock() {
                        *guard = None;
                    }
                    if let Some(current) = presenter.as_mut() {
                        if let Some(phase) = deferred_phase(session.as_ref()) {
                            info!("clear imported skin deferred while session is {phase:?}");
                        } else {
                            install_skin(current);
                            current.render(
                                None,
                                if session.as_ref().is_some_and(Session::shows_opponent) {
                                    RenderOpponentVisibility::Shown
                                } else {
                                    RenderOpponentVisibility::Hidden
                                },
                            );
                        }
                    }
                }
                Ok(Command::RunReport(serial, started_ns, reply)) => {
                    let result = session
                        .as_ref()
                        .filter(|_| session_serial == serial)
                        .ok_or_else(|| "session changed".to_owned())
                        .and_then(|active| active.finished_report(started_ns));
                    if reply
                        .send(result.unwrap_or_else(|error| {
                            serde_json::json!({"error": error}).to_string()
                        }))
                        .is_err()
                    {
                        warn!("result reader disconnected");
                    }
                }
                Ok(Command::DebugDump(reply)) => {
                    let session_json = match session.as_ref().map(Session::debug_json) {
                        Some(Ok(json)) => json,
                        Some(Err(error)) => serde_json::json!({ "error": error }).to_string(),
                        None => "null".to_owned(),
                    };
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
                    let visual = VISUAL_CONFIG.lock().map(|guard| *guard).unwrap_or_default();
                    let skin_loaded = SKIN.lock().ok().is_some_and(|guard| guard.is_some());
                    let session_value: serde_json::Value =
                        serde_json::from_str(&session_json).unwrap_or(serde_json::Value::Null);
                    let renderer_value: serde_json::Value =
                        serde_json::from_str(&renderer_json).unwrap_or(serde_json::Value::Null);
                    let dump = serde_json::json!({
                        "session": session_value,
                        "renderer": renderer_value,
                        "visual": {
                            "object_scale": visual.object_scale,
                            "multi_fx_classic": visual.multi_fx_classic,
                            "alternate_hits": visual.alternate_hits,
                            "background_style": visual.background_style,
                            "frame_style": visual.frame_style,
                            "lane_guide": visual.lane_guide,
                            "judge_area_overlay": visual.judge_area_overlay,
                        },
                        "skin_loaded": skin_loaded,
                        "telemetry": telemetry.value(),
                    })
                    .to_string();
                    if reply.send(dump).is_err() {
                        warn!("debug snapshot receiver was dropped");
                    }
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    info!("shell dropped; render thread exits");
                    return;
                }
            }
        }

        // A drained touch sounds its judgement now instead of waiting for the next
        // vsync: stepping the simulation to the current clock fires the hit sound
        // right away, and presentation below still happens on the frame schedule.
        if touched {
            if let Some(active) = session.as_mut() {
                if let Err(error) = active.advance(monotonic.now_ns()) {
                    error!("touch advance failed: {error}");
                }
            }
        }

        // Visual option changes redraw on this wake-up even without a vsync timestamp (e.g.
        // while paused or in Ready); an in-flight choreographer callback still owns `posted`.
        // A live HUD change must not introduce an extra sampling point on the play clock.
        visual_dirty |= hud_dirty
            && session
                .as_ref()
                .is_some_and(|s| s.phase() != Phase::Playing);
        let vsync_time = u128::try_from(FRAME_TIME_NS.swap(-1, Ordering::Relaxed)).ok();
        if let Some(frame_time) = vsync_time.or_else(|| visual_dirty.then(|| monotonic.now_ns())) {
            if let Some((_, p)) = card.as_mut() {
                if vsync_time.is_some() {
                    p.posted = false;
                }
                plates.retain(|_, plate| match plate.present(p, frame_time) {
                    Ok(()) => true,
                    Err(e) => {
                        error!("menu movie: {e}");
                        false
                    }
                });
            }
            if let (Some(current), Some(active)) = (presenter.as_mut(), session.as_mut()) {
                if vsync_time.is_some() {
                    current.posted = false;
                }
                let (width, height) = current.size();
                active.set_surface(width, height);
                // Frame time and DAC anchors share CLOCK_MONOTONIC. Sampling the
                // looper after dispatch can cross a 60 Hz boundary.
                if let Err(error) = active.advance(frame_time) {
                    error!("frame advance failed: {error}");
                }
                let shows_opponent = active.shows_opponent();
                let scene = active.render_scene();
                let difficulty = scene.difficulty;
                let render_started = std::time::Instant::now();
                let presented = current.render(
                    Some(scene),
                    if shows_opponent {
                        RenderOpponentVisibility::Shown
                    } else {
                        RenderOpponentVisibility::Hidden
                    },
                );
                // Phase 0 baseline: only a play session's successful presentation counts. Menu,
                // card and studio refreshes, failed surface acquisitions and Ready/Paused/Ended
                // frames are not play frames. `render_wall` is the whole `Renderer::render`
                // call including the surface-acquire wait inside it; `render_acquire` is that
                // wait on its own. Scene extraction and the HUD snapshot are outside both.
                if presented && active.phase() == Phase::Playing {
                    telemetry
                        .record_render_wall_ms(render_started.elapsed().as_secs_f64() * 1000.0);
                    telemetry
                        .record_render_acquire_ms(current.renderer.last_acquire_ns() as f64 / 1e6);
                    telemetry.record_frame();
                }
                let mut available = [false; ENTRANCE];
                let mut entrance_frames = 0;
                if let Some((rank, tick)) = active.result_animation(frame_time) {
                    let (title, entrance) = if active.result_is_clear() {
                        (Role::ResultClearTitle, Role::ResultClearEntrance)
                    } else {
                        (Role::ResultFailedTitle, Role::ResultFailedEntrance)
                    };
                    let roles = [
                        Role::RESULT_RANKS[rank],
                        Role::NewRecord,
                        title,
                        Role::RESULT_RANKS[active.opponent_result_rank()],
                        entrance,
                        Role::ResultDifficultyLight,
                    ];
                    for (slot, role) in roles.into_iter().enumerate() {
                        if current.movie_failed[slot] || !current.renderer.has_animation(role) {
                            continue;
                        }
                        let frame = if slot == ENTRANCE {
                            entrance_frames = current.renderer.animation_frames(role);
                            active.result_entrance_tick(tick, entrance_frames)
                        } else {
                            tick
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
                let state_due = state_built_at
                    .is_none_or(|last| frame_time.saturating_sub(last) >= HUD_STATE_REFRESH_NS);
                if state_due {
                    // Build outside the lock: `nativeState` clones the snapshot from the JNI
                    // thread and must never wait for chart/JSON work on the render thread.
                    let snapshot = active.state_json_for_field(
                        session_serial,
                        available,
                        entrance_frames,
                        |grade| current.renderer.draws_caption(grade),
                    );
                    match snapshot {
                        Ok(snapshot) => {
                            if let Ok(mut guard) = state.lock() {
                                *guard = snapshot;
                            }
                        }
                        Err(error) => error!("HUD snapshot failed: {error}"),
                    }
                    state_built_at = Some(frame_time);
                }
            } else if let Some(current) = presenter.as_mut() {
                if vsync_time.is_some() {
                    current.posted = false;
                }
                current.render(None, RenderOpponentVisibility::Hidden);
            }
            // Publish every display tick, independently of JSON throttling. Commands that
            // change a paused scene or reset the transport also work without a surface.
            if let Some(active) = &session {
                let enabled = VISUAL_CONFIG
                    .lock()
                    .is_ok_and(|config| config.bigbang_shake);
                let frame = motion.apply(active.hud_frame(session_serial), enabled);
                if let Ok(mut slot) = HUD_FRAME.lock() {
                    *slot = Some(frame);
                }
            }
            // Phase 0 baseline: one summary line every two seconds on `rbtelemetry`
            // (`adb logcat -s RecollectBeat`); the window restarts after each line. The audio
            // callback count is cumulative for the current stream, so it carries across.
            let xruns = session.as_ref().map_or(0, Session::audio_xruns);
            telemetry.log_if_due(frame_time, xruns);
        }
    }
}
