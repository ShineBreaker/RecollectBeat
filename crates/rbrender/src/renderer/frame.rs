use super::*;

impl Renderer {
    /// Draw one scene. `show_opponent` controls the upper-half guide lines; the scene itself has
    /// already been filtered by the playback layer.
    pub fn render(&mut self, scene: Option<&Scene>, opponent: OpponentVisibility) -> bool {
        let show_opponent = opponent.is_shown();
        self.frame_diagnostics = FrameDiagnostics::default();
        let mut frame_diagnostics = FrameDiagnostics::default();
        let proj = self.playfield_projection();
        let effective_perspective = self.effective_perspective();
        let globals = globals_for_projection(
            &proj,
            self.config.width,
            self.config.height,
            effective_perspective.cover_bottom_y(),
        );
        let (scale, offset) = view_transform_fit(self.config.width, self.config.height, self.fit);
        let y_top = ((1.0 - offset[1]) / scale[1]).min(0.0);
        let y_bottom = ((-1.0 - offset[1]) / scale[1]).max(PLAY_H);
        let has_imported_frame =
            self.animations_enabled && scene.is_some() && self.frame_style != u32::MAX && {
                let role = crate::animation::Role::STAGE_FRAMES
                    .get(self.frame_style as usize)
                    .copied()
                    .unwrap_or(crate::animation::Role::Frame1);
                [role, crate::animation::Role::Frame1]
                    .into_iter()
                    .any(|r| self.animations.contains_key(&(r as u32)))
            };
        self.outer_frame_instances.clear();
        let cover_style = self.background_style == crate::COVER_BACKGROUND_STYLE;
        let cover_draw = cover_style && self.cover_bind_group.is_some();
        let beat_pulse = scene.map_or(1.0, |s| s.beat_pulse);
        if !cover_draw && (proj.is_perspective || self.config.width > self.config.height) {
            // Full-bleed immersive sky covers the wings and letterbox margins without seams.
            stage_frame::push_immersive_background(
                &mut self.outer_frame_instances,
                self.half_red,
                beat_pulse,
                self.surface_srgb,
            );
        } else if !cover_draw {
            stage_frame::push_outer_extension(
                &mut self.outer_frame_instances,
                (y_top, y_bottom),
                self.half_red,
                has_imported_frame,
                beat_pulse,
                self.surface_srgb,
            );
        }
        if !cover_draw && (self.background_brightness - 1.0).abs() > f32::EPSILON {
            for instance in &mut self.outer_frame_instances {
                instance.color[0] *= self.background_brightness;
                instance.color[1] *= self.background_brightness;
                instance.color[2] *= self.background_brightness;
            }
        }
        self.instance_buffer.advance_slot();
        self.instance_buffer.clear();
        let mut ready_range = 0..0;
        {
            let instances = self.instance_buffer.data_mut();
            let skin = self.skin.as_ref().filter(|_| self.skin_enabled);
            let geo = scene.map(|scene| scene.geo).unwrap_or_default();
            let background = scene
                .filter(|_| self.animations_enabled && !cover_style)
                .and_then(|s| BackgroundMovie::select(s, self.background_style, &self.animations));
            self.background_cache.prepare(
                opponent,
                geo,
                self.surface_srgb,
                if skin.is_some() {
                    FeatureState::Enabled
                } else {
                    FeatureState::Disabled
                },
                self.playfield_decor,
                background,
                proj.is_perspective,
                proj.far_horizon_logical_y,
                self.stage_panel_opacity,
            );
            instances.extend_from_slice(self.background_cache.instances());
            let line_alpha = scene.map_or([1.0; 2], |s| {
                [s.judge_line_center_percent, s.judge_line_glow_percent]
                    .map(|p| f32::from(p) / 100.0)
            });
            background::draw_judge_line(
                instances,
                skin,
                geo.line_local as f32,
                if self.half_red.1 {
                    Palette::Red
                } else {
                    Palette::Blue
                },
                line_alpha,
                self.surface_srgb,
            );
            if show_opponent {
                background::draw_judge_line(
                    instances,
                    skin,
                    geo.line_opponent as f32,
                    if self.half_red.0 {
                        Palette::Red
                    } else {
                        Palette::Blue
                    },
                    line_alpha,
                    self.surface_srgb,
                );
            }
            let clips = note_animation::NoteClips(
                self.animations_enabled
                    .then_some(&self.animations)
                    .filter(|layers| scene.is_some() && !layers.is_empty()),
            );
            // : the six glows advance with the stage background even during READY.
            let tick = scene.map_or(0, |s| s.stage_tick);
            // The HUD shake counts from the latest local bigbang hit, never from the stage
            // clock: a disabled switch reads as no shake at all.
            let shake = shake_tick(self.bigbang_shake, scene.and_then(|s| s.bigbang_hit_age));
            let hard = scene.is_some_and(|s| s.gauge_mode.is_hard());
            let hud_x = if hard {
                self.hard_hud_swing.at(shake)
            } else {
                self.hud_swing.at(shake)
            };
            let bar_x = self.hard_bar_swing.at(shake);
            if let Some(scene) = scene {
                if !self.hide_field_hud {
                    if hard {
                        clips.hard_hud(
                            instances,
                            scene,
                            skin,
                            self.half_red,
                            if scene.score_readouts[1].is_some() {
                                opponent
                            } else {
                                OpponentVisibility::Hidden
                            },
                            hud_x,
                            bar_x,
                            self.surface_srgb,
                        );
                    } else {
                        if let Some(sk) = skin {
                            sk.score_panel.draw(
                                instances,
                                scene,
                                sk,
                                self.half_red,
                                hud_x,
                                self.surface_srgb,
                            );
                        }
                        clips.gauges(
                            instances,
                            scene,
                            skin,
                            self.half_red,
                            if scene.score_readouts[1].is_some() {
                                opponent
                            } else {
                                OpponentVisibility::Hidden
                            },
                            hud_x,
                            self.surface_srgb,
                        );
                    }
                }
                let wanted = hard && scene.life[0].danger();
                let (alpha, effect_alpha) = self.danger.advance(
                    tick,
                    if wanted {
                        FeatureState::Enabled
                    } else {
                        FeatureState::Disabled
                    },
                );
                if alpha > 0.0 {
                    let drawn = clips.sprite(
                        instances,
                        crate::animation::Role::Danger,
                        (PLAY_W / 2.0, PLAY_H / 2.0),
                        tick,
                        1.0,
                        0.0,
                        alpha,
                    );
                    if !drawn {
                        clips.danger_bands(instances, skin, tick, alpha, self.surface_srgb);
                    }
                }
                if effect_alpha > 0.0
                    && !clips.sprite(
                        instances,
                        crate::animation::Role::DangerEff,
                        (PLAY_W / 2.0, PLAY_H / 2.0),
                        tick,
                        1.0,
                        0.0,
                        effect_alpha,
                    )
                {
                    clips.danger_wash(instances, effect_alpha, self.surface_srgb);
                }
            }
            let pulse = scene.map_or(1.0, |s| s.beat_pulse);
            for (upper, y, red) in [
                (false, geo.aux_local, self.half_red.1),
                (true, geo.aux_opponent, self.half_red.0),
            ] {
                if upper && !show_opponent {
                    continue;
                }
                rings::RingRow {
                    upper,
                    y: y as f32,
                    red,
                    scale: self.object_scale,
                    entry_alpha: line_alpha[0],
                }
                .draw(
                    instances,
                    &self.ring_xs,
                    skin,
                    clips,
                    tick,
                    pulse,
                    self.surface_srgb,
                );
            }
            if let Some(scene) = scene {
                ready_range = self.scene_instances.push_scene_instances(
                    instances,
                    scene,
                    self.surface_srgb,
                    skin,
                    clips,
                    VisualStyle {
                        frame_style: self.frame_style,
                        object_scale: self.object_scale,
                        object_scale_base: self.object_scale_base,
                        caption_layout: self.caption_layout,
                        multi_fx: self.multi_fx,
                        alternate_hits: self.alternate_hits,
                        lane_guide: self.lane_guide,
                        judge_area_overlay: self.judge_area_overlay,
                        beam_color: self.beam_color,
                        half_red: self.half_red,
                        show_opponent: opponent,
                    },
                    effective_perspective,
                    &proj,
                );
                // The failed shutter covers the field, notes and captions (CStageFailedShutter).
                if let Some(age) = scene.failed_age {
                    clips.failed_shutter(instances, age, self.surface_srgb);
                }
            } else if !proj.is_perspective {
                stage_frame::push_default_stage_frame(
                    instances,
                    self.half_red,
                    opponent,
                    1.0,
                    self.surface_srgb,
                );
            }
        }

        self.peak_frame_instances = self.peak_frame_instances.max(self.instance_buffer.len());
        if self.instance_buffer.ensure_capacity(&self.device) {
            self.background_cache.invalidate_upload();
        }
        self.background_cache.upload_if_changed(
            &self.queue,
            self.instance_buffer.buffer(),
            self.instance_buffer.slot(),
        );

        if self.uploaded_globals.get() != Some(globals) {
            self.queue
                .write_buffer(&self.globals, 0, bytemuck::bytes_of(&globals));
            self.uploaded_globals.set(Some(globals));
        }
        let batch_stats = self.prepare_animation_batches(
            if scene.is_some() && self.animations_enabled && self.animation_pipelines.is_some() {
                FeatureState::Enabled
            } else {
                FeatureState::Disabled
            },
            &ready_range,
        );
        frame_diagnostics.animation_runs = batch_stats.runs;
        frame_diagnostics.animation_single_runs = batch_stats.single_runs;
        frame_diagnostics.animation_instances = batch_stats.instances;
        frame_diagnostics.animation_batch_draws = batch_stats.draws;
        frame_diagnostics.animation_batch_vertices = batch_stats.vertices;

        let texture = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(texture) => texture,
            wgpu::CurrentSurfaceTexture::Suboptimal(texture) => texture,
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                self.record_surface_error("surface needs reconfiguration");
                self.surface.configure(&self.device, &self.config);
                return false;
            }
            wgpu::CurrentSurfaceTexture::Timeout => {
                self.record_surface_error("surface acquisition timed out");
                return false;
            }
            wgpu::CurrentSurfaceTexture::Occluded => {
                self.record_surface_error("surface is occluded");
                return false;
            }
            wgpu::CurrentSurfaceTexture::Validation => {
                self.record_surface_error("surface validation failed");
                return false;
            }
        };
        let view = texture
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("rbviewer frame"),
            });
        if !self.outer_frame_instances.is_empty() {
            pack_instances(
                &self.outer_frame_instances,
                &mut self.outer_frame_gpu_instances,
            );
            let count = self.outer_frame_gpu_instances.len().min(64);
            self.queue.write_buffer(
                &self.outer_frame_buffer,
                0,
                bytemuck::cast_slice(&self.outer_frame_gpu_instances[..count]),
            );
        }
        if cover_draw {
            let quad = background::build_cover_quad(
                self.cover_size,
                [self.config.width, self.config.height],
                self.background_brightness,
            );
            let gpu = GpuInstance::from(&quad);
            self.queue
                .write_buffer(&self.cover_instance_buffer, 0, bytemuck::bytes_of(&gpu));
        }
        let background_len = self.background_cache.len();
        self.instance_buffer
            .upload_dynamic(&mut self.staging_belt, &mut encoder, background_len);
        {
            let attachment = Some(wgpu::RenderPassColorAttachment {
                view: &view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(clear_color(self.surface_srgb)),
                    store: wgpu::StoreOp::Store,
                },
            });
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("rbviewer frame"),
                color_attachments: &[attachment],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            if cover_draw {
                if let Some(cover_bg) = self.cover_bind_group.as_ref() {
                    pass.set_scissor_rect(0, 0, self.config.width, self.config.height);
                    pass.set_pipeline(&self.pipeline);
                    pass.set_vertex_buffer(0, self.cover_instance_buffer.slice(..));
                    pass.set_bind_group(0, cover_bg, &[]);
                    pass.draw(0..6, 0..1);
                }
            }
            if !self.outer_frame_instances.is_empty() {
                let outer_count = self.outer_frame_instances.len().min(64) as u32;
                pass.set_scissor_rect(0, 0, self.config.width, self.config.height);
                pass.set_pipeline(&self.pipeline);
                pass.set_vertex_buffer(0, self.outer_frame_buffer.slice(..));
                pass.set_bind_group(0, &self.bind_group, &[]);
                pass.draw(0..6, 0..outer_count);
            }
            let (sx, sy, sw, sh) = proj.scissor_rect();
            pass.set_scissor_rect(sx, sy, sw, sh);
            let mut quads_active = false;
            let mut quad_source = None;
            let mut batch_buffers = false;
            let mut batch_blend = None;
            let mut batch_role = None;
            for op in &self.render_ops {
                match op {
                    RenderOp::Quads {
                        source,
                        ready,
                        start,
                        end,
                        ..
                    } => {
                        frame_diagnostics.ordinary_quad_draw_calls += self.draw_quads(
                            &mut pass,
                            *source,
                            *start..*end,
                            if *ready {
                                FeatureState::Enabled
                            } else {
                                FeatureState::Disabled
                            },
                            &mut quads_active,
                            &mut quad_source,
                        );
                        batch_buffers = false;
                        batch_blend = None;
                        batch_role = None;
                    }
                    RenderOp::Batch {
                        role,
                        blend,
                        vertices,
                        ..
                    } => {
                        let Some(layer) = self.animations.get(role) else {
                            continue;
                        };
                        let Some(atlas) = &layer.atlas else {
                            continue;
                        };
                        let Some(pipelines) = &self.animation_pipelines else {
                            continue;
                        };
                        let damage_scissor = if *role == crate::animation::Role::Damage as u32 {
                            let Some(scene) = scene else {
                                continue;
                            };
                            // The cabinet frame covers the portion of a border flash outside
                            // gameplay. Clip in screen space, for either anchor.
                            if proj.is_perspective {
                                pass.set_scissor_rect(0, 0, self.config.width, self.config.height);
                            } else {
                                let (x, y, w, h) = field_effect_rect_between_fit(
                                    self.config.width,
                                    self.config.height,
                                    self.fit,
                                    scene.geo.border_opponent as f32,
                                    scene.geo.border_local as f32,
                                );
                                if h == 0 {
                                    continue;
                                }
                                pass.set_scissor_rect(x, y, w, h);
                            }
                            true
                        } else {
                            false
                        };
                        if batch_blend != Some(*blend) {
                            pass.set_pipeline(&pipelines[blend.pipeline_index()]);
                            batch_blend = Some(*blend);
                        }
                        if batch_role != Some(*role) {
                            pass.set_bind_group(0, atlas.bind_group.as_ref(), &[]);
                            batch_role = Some(*role);
                        }
                        if !batch_buffers {
                            pass.set_vertex_buffer(
                                0,
                                self.batch_vertex_buffers[self.batch_vertex_slot].slice(..),
                            );
                            pass.set_vertex_buffer(1, self.identity_instance.slice(..));
                            batch_buffers = true;
                        }
                        quads_active = false;
                        quad_source = None;
                        pass.draw(vertices.clone(), 0..1);
                        if damage_scissor {
                            pass.set_scissor_rect(sx, sy, sw, sh);
                        }
                    }
                    RenderOp::Fallback {
                        role,
                        sampled,
                        start,
                        end,
                        ..
                    } => {
                        let Some(layer) = self.animations.get(role) else {
                            continue;
                        };
                        let Some(pipelines) = &self.animation_pipelines else {
                            continue;
                        };
                        let Some(scene) = scene else {
                            continue;
                        };
                        quads_active = false;
                        quad_source = None;
                        batch_buffers = false;
                        batch_blend = None;
                        batch_role = None;
                        let offset = (*start as usize * size_of::<GpuInstance>()) as u64;
                        pass.set_vertex_buffer(1, self.instance_buffer.buffer().slice(offset..));
                        let count = *end - *start;
                        let damage_scissor = *role == crate::animation::Role::Damage as u32;
                        if damage_scissor {
                            if proj.is_perspective {
                                pass.set_scissor_rect(0, 0, self.config.width, self.config.height);
                            } else {
                                let (x, y, w, h) = field_effect_rect_between_fit(
                                    self.config.width,
                                    self.config.height,
                                    self.fit,
                                    scene.geo.border_opponent as f32,
                                    scene.geo.border_local as f32,
                                );
                                if h == 0 {
                                    continue;
                                }
                                pass.set_scissor_rect(x, y, w, h);
                            }
                        }
                        layer.draw_sampled_instances(
                            &mut pass,
                            pipelines,
                            *sampled,
                            self.half_red,
                            scene.difficulty,
                            0..count,
                        );
                        if damage_scissor {
                            pass.set_scissor_rect(sx, sy, sw, sh);
                        }
                    }
                }
            }
        }
        self.frame_diagnostics = frame_diagnostics;
        self.staging_belt.finish();
        self.queue.submit(Some(encoder.finish()));
        self.staging_belt.recall();
        self.queue.present(texture);
        true
    }

    fn draw_quads(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        source: QuadSource,
        range: std::ops::Range<u32>,
        ready: FeatureState,
        active: &mut bool,
        active_source: &mut Option<QuadSource>,
    ) -> usize {
        if range.is_empty() {
            return 0;
        }
        if !*active {
            pass.set_pipeline(&self.pipeline);
            *active = true;
            *active_source = None;
        }
        if *active_source != Some(source) {
            let buffer = match source {
                QuadSource::Instances => self.instance_buffer.buffer().slice(..),
                QuadSource::Staged => {
                    self.staged_instance_buffers[self.staged_instance_slot].slice(..)
                }
            };
            pass.set_vertex_buffer(0, buffer);
            *active_source = Some(source);
        }
        pass.set_bind_group(
            0,
            if ready.is_enabled() {
                &self.ready_letters
            } else {
                &self.bind_group
            },
            &[],
        );
        pass.draw(0..6, range);
        1
    }

    fn record_surface_error(&self, message: &str) {
        self.diagnostics.record_surface_error(message);
    }

    pub fn diagnostics_json(&self) -> String {
        self.diagnostics.json(
            self.instance_buffer.len(),
            self.peak_frame_instances,
            self.instance_buffer.capacity(),
            self.frame_diagnostics,
        )
    }
}
