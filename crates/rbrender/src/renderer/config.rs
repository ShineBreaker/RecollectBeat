use super::*;

impl Renderer {
    /// Note-size profiles from the customize sliders: Android phones step -3..+2 around the
    /// 96 px (4/3) lane-pitch baseline; tablets and the web viewer keep -3..+1 around the 72 px
    /// (1.0) baseline. Callers pass the current factor and the profile's step-0 baseline (used
    /// to cap wide-slide artwork); rendering-only, judgement geometry never sees either.
    pub fn set_object_scale(&mut self, scale: f32, base: f32) {
        if scale.is_finite() && scale > 0.1 && base.is_finite() && base > 0.1 {
            self.object_scale = scale;
            self.object_scale_base = base;
        }
    }

    pub fn set_hit_styles(&mut self, lower: HitStyle, upper: HitStyle) {
        self.alternate_hits = [lower, upper];
    }

    /// Stage background movie index (`gmbg_00..02`); `u32::MAX` means none (plain panel),
    /// and [`crate::COVER_BACKGROUND_STYLE`] selects the uploaded cover texture.
    pub fn set_background_style(&mut self, style: u32) {
        self.background_style = style;
    }

    /// Uploads RGBA8 cover pixels as the fullscreen background texture. Zero width or height
    /// clears the cover. Pixels are expected in RGBA byte order matching `width * height * 4`.
    pub fn set_cover_background(
        &mut self,
        width: u32,
        height: u32,
        pixels: &[u8],
    ) -> Result<(), String> {
        if width == 0 || height == 0 {
            self.clear_cover_background();
            return Ok(());
        }
        let limit = self.device.limits().max_texture_dimension_2d;
        if width > limit || height > limit {
            return Err(format!(
                "cover {width}x{height} exceeds device texture limit {limit}"
            ));
        }
        let expected = u64::from(width)
            .checked_mul(u64::from(height))
            .and_then(|v| v.checked_mul(4))
            .ok_or_else(|| "cover extent overflow".to_owned())?;
        if pixels.len() as u64 != expected {
            return Err(format!(
                "cover pixels length {} != expected {expected}",
                pixels.len()
            ));
        }
        let format = if self.surface_srgb.is_srgb() {
            wgpu::TextureFormat::Rgba8UnormSrgb
        } else {
            wgpu::TextureFormat::Rgba8Unorm
        };
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("rbviewer cover background"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            pixels,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(width * 4),
                rows_per_image: Some(height),
            },
            texture.size(),
        );
        let view = texture.create_view(&Default::default());
        let bind_group = create_bind_group(
            &self.device,
            &self.bind_group_layout,
            &self.globals,
            &self.sampler,
            &view,
            &self.lettering,
            &self.white_view,
        );
        self.cover_texture = Some(texture);
        self.cover_bind_group = Some(bind_group);
        self.cover_size = [width, height];
        Ok(())
    }

    pub fn clear_cover_background(&mut self) {
        self.cover_texture = None;
        self.cover_bind_group = None;
        self.cover_size = [0, 0];
    }

    /// Uploads one behind-notes HUD snapshot as straight RGBA8 pixels (`width * height * 4`).
    /// The texture is created with the same format rules and sampling path as the cover image,
    /// so the shader premultiplies it once during blending. Replaces any previous texture for
    /// `id`; zero dimensions or mismatched pixels are rejected.
    pub fn set_hud_under_image(
        &mut self,
        id: u32,
        width: u32,
        height: u32,
        pixels: &[u8],
    ) -> Result<(), String> {
        let limit = self.device.limits().max_texture_dimension_2d;
        if width == 0 || height == 0 || width > limit || height > limit {
            return Err(format!(
                "hud under image {id} has invalid extent {width}x{height} (limit {limit})"
            ));
        }
        let expected = u64::from(width)
            .checked_mul(u64::from(height))
            .and_then(|v| v.checked_mul(4))
            .ok_or_else(|| "hud under image extent overflow".to_owned())?;
        if pixels.len() as u64 != expected {
            return Err(format!(
                "hud under image {id} pixels length {} != expected {expected}",
                pixels.len()
            ));
        }
        let upload = |texture: &wgpu::Texture| {
            self.queue.write_texture(
                texture.as_image_copy(),
                pixels,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(width * 4),
                    rows_per_image: Some(height),
                },
                texture.size(),
            );
        };
        if let Some(slot) = self.hud_under_textures.get(&id) {
            if slot.texture.width() == width && slot.texture.height() == height {
                upload(&slot.texture);
                return Ok(());
            }
        }
        let format = if self.surface_srgb.is_srgb() {
            wgpu::TextureFormat::Rgba8UnormSrgb
        } else {
            wgpu::TextureFormat::Rgba8Unorm
        };
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("rbviewer hud under"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        upload(&texture);
        let view = texture.create_view(&Default::default());
        let bind_group = create_bind_group(
            &self.device,
            &self.bind_group_layout,
            &self.globals,
            &self.sampler,
            &view,
            &self.lettering,
            &self.white_view,
        );
        self.hud_under_textures.insert(
            id,
            hud_under::HudUnderTexture {
                texture,
                bind_group,
            },
        );
        Ok(())
    }

    /// Drops one behind-notes HUD texture. Quads still referencing it are skipped until a new
    /// image is uploaded.
    pub fn remove_hud_under_image(&mut self, id: u32) {
        self.hud_under_textures.remove(&id);
    }

    /// Replaces the normalized screen-space HUD entries from the JSON array contract:
    /// `[{"id":1,"x":0.1,"y":0.2,"w":0.3,"h":0.1,"angle":0,"alpha":1}]` for uploaded snapshots and
    /// `[{"widget":"score","x":0.1,"y":0.2,"w":0.3,"h":0.1,"angle":0,"alpha":1,"style":"arcade_bitmap"}]`
    /// for the twelve natively drawn components. `x`/`y` are the top-left corner in `0..1` screen
    /// coordinates (origin top-left, y down), `w`/`h` are fractions of the screen, `angle` is
    /// degrees clockwise and `alpha` is clamped to `0..1`. Invalid input is rejected and leaves
    /// the previously installed entries untouched.
    pub fn set_hud_under_quads_json(&mut self, json: &str) -> Result<(), String> {
        self.hud_under_quads = hud_under::parse_hud_under_quads(json)?;
        Ok(())
    }

    /// Feeds the latest gameplay HUD snapshot. The native behind-notes widget layer reads values
    /// and shake offsets from it every frame, so the platform calls this once per frame before
    /// [`Renderer::render`] instead of pushing per-frame quad JSON.
    pub fn set_gameplay_hud(&mut self, frame: &rbviewer_core::hud::HudFrame) {
        self.gameplay_hud = Some(*frame);
    }

    /// Clears both behind-notes HUD entries and uploaded snapshots. The built-in HUD font stays
    /// resident because it is not owned by the layout.
    pub fn clear_hud_under(&mut self) {
        self.hud_under_quads.clear();
        self.hud_under_textures.clear();
    }

    /// Multiplier applied to background RGB (`0.0..=1.0`, default `1.0`): cover texture when
    /// active, otherwise the default night-sky backdrop. Notes, judge lines and HUD are unaffected.
    pub fn set_background_brightness(&mut self, brightness: f32) {
        self.background_brightness = if brightness.is_finite() {
            brightness.clamp(0.0, 1.0)
        } else {
            1.0
        };
    }

    /// Sets the stage panel to semi-transparent black with the given alpha (`0.0..=1.0`).
    pub fn set_stage_opacity(&mut self, opacity: f32) {
        self.stage_panel_opacity = Some(if opacity.is_finite() {
            opacity.clamp(0.0, 1.0)
        } else {
            0.5
        });
    }

    /// Stage frame movie index (`gmframe_00..05`); `u32::MAX` means no frame overlay.
    pub fn set_frame_style(&mut self, style: u32) {
        self.frame_style = style;
    }

    pub fn set_multi_fx(&mut self, multi_fx: MultiFx) {
        self.multi_fx = multi_fx;
    }

    /// How the logical field fits the surface. The web viewer keeps the default letterbox;
    /// the Android player switches to width-first so the field always spans the phone width
    /// and only the dead vertical margin crops on wider screens.
    pub fn set_fit(&mut self, fit: Fit) {
        self.fit = fit;
    }

    pub fn fit(&self) -> Fit {
        self.fit
    }

    /// Tilted-track perspective settings; stored sanitized. Default is flat 2D.
    pub fn set_perspective(&mut self, perspective: PlayfieldPerspective) {
        self.perspective = perspective.sanitized();
    }

    pub fn perspective(&self) -> PlayfieldPerspective {
        self.perspective
    }

    /// Perspective after applying dual-play fallback (two players always get a flat field).
    pub fn effective_perspective(&self) -> PlayfieldPerspective {
        resolve_effective_perspective(self.perspective, self.dual_play)
    }

    /// Resolved logical-to-clip projection for the current surface, fit and perspective.
    pub fn playfield_projection(&self) -> PlayfieldProjection {
        projection_for(
            self.config.width,
            self.config.height,
            self.fit,
            self.perspective,
            self.dual_play,
        )
    }

    /// Judgement-point ring x positions; see the `ring_xs` field docs.
    pub fn set_ring_xs(&mut self, xs: Vec<f32>) {
        if !xs.is_empty() {
            self.ring_xs = xs;
        }
    }

    pub fn ring_xs(&self) -> &[f32] {
        &self.ring_xs
    }

    /// The lower half is local in single play and chart side 1 in dual play.
    pub fn set_player_side(&mut self, player_side: u8) {
        self.dual_play = player_side == 2;
        let lower_side = if player_side == 2 { 1 } else { player_side };
        let lower_red = rbviewer_core::scene::is_red_chart_side(lower_side);
        self.set_half_palette(
            if lower_red {
                Palette::Blue
            } else {
                Palette::Red
            },
            if lower_red {
                Palette::Red
            } else {
                Palette::Blue
            },
        );
    }

    /// Select the chart palette shown on each screen half.
    pub fn set_half_palette(&mut self, upper: Palette, lower: Palette) {
        self.half_red = (upper.is_red(), lower.is_red());
    }

    /// Simultaneous-beam color; `None` hides the beam. See `VisualStyle::beam_color`.
    pub fn set_beam_color(&mut self, color: Option<[f32; 3]>) {
        self.beam_color = color;
    }

    pub fn set_lane_guide(&mut self, state: FeatureState) {
        self.lane_guide = state.is_enabled();
    }

    pub fn set_playfield_decor(&mut self, state: FeatureState) {
        self.playfield_decor = state;
    }

    /// Show the fixed touch-judgement zones (product extension).
    pub fn set_judge_area_overlay(&mut self, state: FeatureState) {
        self.judge_area_overlay = state.is_enabled();
    }

    /// Player caption scale and fraction from the line towards the ring. The
    /// viewer uses the cabinet placements until a client requests its own layout.
    pub fn set_caption_layout(&mut self, scale: f32, fraction: f32) {
        self.caption_layout = Some((scale.clamp(0.5, 2.0), fraction.clamp(0.2, 0.8)));
    }

    /// Imported or built-in lettering covers each ordinary judgement slot.
    pub fn draws_caption(&self, grade: rbviewer_core::scene::Grade) -> bool {
        use rbviewer_core::scene::Grade;
        matches!(
            grade,
            Grade::Just | Grade::Great | Grade::Good | Grade::Keep | Grade::Miss
        )
    }

    pub fn backend(&self) -> &str {
        &self.backend
    }

    /// Negotiated surface format (`Bgra8UnormSrgb` etc.): sRGB conversion in the shader depends
    /// on it, so a mismatch shows up as washed-out or crushed colours.
    pub fn surface_format(&self) -> &str {
        &self.surface_format
    }

    /// Size of the letterboxed surface in physical pixels.
    pub fn surface_size(&self) -> (u32, u32) {
        (self.config.width, self.config.height)
    }

    /// Install a skin atlas. The pixel buffer is RGBA8 with rows top-to-bottom; the manifest
    /// comes from the imported skin pack. Validation runs before touching GPU state so a
    /// rejected atlas leaves the active/fallback skin untouched.
    pub fn set_skin(
        &mut self,
        manifest_json: &str,
        pixels: &[u8],
        width: u32,
        height: u32,
    ) -> Result<String, String> {
        let (view, primary, sprite_count, role_count) =
            self.upload_skin_atlas("rbviewer skin atlas", manifest_json, pixels, width, height)?;
        self.primary_atlas_view = Some(view);
        self.primary_skin = Some(primary);
        self.rebuild_active_skin();
        self.prewarm();
        Ok(serde_json::json!({
            "sprites": sprite_count,
            "roles": role_count,
            "atlas": { "width": width, "height": height },
        })
        .to_string())
    }

    /// Install the built-in skin atlas used both as the default theme and as the per-role
    /// fallback beneath any partial imported skin.
    pub fn set_fallback_skin(
        &mut self,
        manifest_json: &str,
        pixels: &[u8],
        width: u32,
        height: u32,
    ) -> Result<String, String> {
        let (view, fallback, sprite_count, role_count) = self.upload_skin_atlas(
            "rbviewer fallback skin atlas",
            manifest_json,
            pixels,
            width,
            height,
        )?;
        self.fallback_atlas_view = Some(view);
        self.fallback_skin = Some(fallback);
        self.rebuild_active_skin();
        self.prewarm();
        Ok(serde_json::json!({
            "sprites": sprite_count,
            "roles": role_count,
            "atlas": { "width": width, "height": height },
        })
        .to_string())
    }

    /// Remove the imported primary skin, promoting the built-in fallback skin if present.
    pub fn clear_primary_skin(&mut self) {
        self.primary_atlas_view = None;
        self.primary_skin = None;
        self.rebuild_active_skin();
    }

    fn upload_skin_atlas(
        &self,
        label: &str,
        manifest_json: &str,
        pixels: &[u8],
        width: u32,
        height: u32,
    ) -> Result<(wgpu::TextureView, std::sync::Arc<Skin>, usize, usize), String> {
        let manifest = skin::parse_and_validate_manifest(manifest_json, width, height)?;
        let limit = self.device.limits().max_texture_dimension_2d;
        if width > limit || height > limit {
            return Err(format!(
                "skin atlas {width}x{height} exceeds device texture limit {limit}"
            ));
        }
        let expected = usize::try_from(u64::from(width) * u64::from(height) * 4)
            .map_err(|_| "skin atlas extent overflow".to_owned())?;
        if pixels.len() < expected {
            return Err(format!(
                "skin pixels too short: {} < {}",
                pixels.len(),
                expected
            ));
        }

        let format = if self.surface_srgb.is_srgb() {
            wgpu::TextureFormat::Rgba8UnormSrgb
        } else {
            wgpu::TextureFormat::Rgba8Unorm
        };
        let extent = wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        };
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: extent,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &pixels[..expected],
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(width * 4),
                rows_per_image: Some(height),
            },
            extent,
        );
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let sprite_count = manifest.sprites.len();
        let role_count = manifest.roles.len();
        let skin = std::sync::Arc::new(Skin::from_manifest(manifest));
        Ok((view, skin, sprite_count, role_count))
    }

    fn rebuild_active_skin(&mut self) {
        self.background_cache.invalidate();
        // 皮肤图集换了，之前解析好的 HUD 字形角色作废。
        self.hud_glyphs.invalidate();
        let (primary_view, fallback_view, merged) = match (&self.primary_skin, &self.fallback_skin)
        {
            (Some(primary), fallback) => {
                let p_view = self.primary_atlas_view.as_ref().unwrap_or(&self.white_view);
                let f_view = self
                    .fallback_atlas_view
                    .as_ref()
                    .unwrap_or(&self.white_view);
                let skin = Skin {
                    sprites: primary.sprites.clone(),
                    roles: primary.roles.clone(),
                    style: primary.style.clone(),
                    atlas_w: primary.atlas_w,
                    atlas_h: primary.atlas_h,
                    fallback: fallback.clone(),
                    hot: Default::default(),
                };
                skin.warm_hot();
                (p_view, f_view, Some(skin))
            }
            (None, Some(fallback)) => {
                let p_view = self
                    .fallback_atlas_view
                    .as_ref()
                    .unwrap_or(&self.white_view);
                let skin = Skin {
                    sprites: fallback.sprites.clone(),
                    roles: fallback.roles.clone(),
                    style: fallback.style.clone(),
                    atlas_w: fallback.atlas_w,
                    atlas_h: fallback.atlas_h,
                    fallback: None,
                    hot: Default::default(),
                };
                skin.warm_hot();
                (p_view, &self.white_view, Some(skin))
            }
            (None, None) => (&self.white_view, &self.white_view, None),
        };
        self.bind_group = create_bind_group(
            &self.device,
            &self.bind_group_layout,
            &self.globals,
            &self.sampler,
            primary_view,
            &self.lettering,
            fallback_view,
        );
        self.skin_enabled = merged.is_some();
        self.skin = merged;
    }

    pub fn set_skin_enabled(&mut self, state: FeatureState) {
        let enabled = state.is_enabled();
        if self.skin.is_some() && self.skin_enabled != enabled {
            self.skin_enabled = enabled;
            self.background_cache.invalidate_upload();
        }
    }

    fn ensure_animation_pipelines(&mut self, layer_count: usize) {
        if layer_count != 0 && self.animation_pipelines.is_none() {
            self.animation_pipelines = Some(animation::pipelines(self));
        }
    }

    pub fn set_animations(
        &mut self,
        assets: &crate::animation::AnimationAssets,
    ) -> Result<(), String> {
        self.set_animation_layers(assets, |_| true)
    }

    /// Menu surfaces upload only their own artwork; the field owns its separate GPU cache.
    pub fn set_animation_layers(
        &mut self,
        assets: &crate::animation::AnimationAssets,
        include: impl Fn(crate::animation::Role) -> bool,
    ) -> Result<(), String> {
        let layers = animation::upload_layers(self, assets, include)?;
        self.ensure_animation_pipelines(layers.len());
        self.animations = layers;
        self.prewarm();
        Ok(())
    }

    /// Drop every installed animation layer before a batched rebuild.
    pub fn clear_animation_layers(&mut self) {
        self.animations.clear();
    }

    /// Upload one archive's roles and merge them into the installed layers. Callers decode
    /// one archive at a time so only its decoded pixels are resident during the upload, then
    /// call [`Self::finish_animation_layers`] once the whole set is installed.
    pub fn append_animation_layers(
        &mut self,
        assets: &crate::animation::AnimationAssets,
        include: impl Fn(crate::animation::Role) -> bool,
    ) -> Result<(), String> {
        let layers = animation::upload_layers(self, assets, include)?;
        self.ensure_animation_pipelines(layers.len());
        self.animations.extend(layers);
        Ok(())
    }

    /// Warm the animation paths after a batched rebuild. Doing this once at the end avoids
    /// re-prewarming every installed layer after each archive.
    pub fn finish_animation_layers(&mut self) {
        self.prewarm();
    }

    /// Execute one tiny offscreen pass covering every blend pipeline and texture binding.
    ///
    /// ANGLE compiles/initializes shader and texture state lazily on first use. Left until the
    /// first dense playfield frame, those one-time 20-75 ms stalls show up as dropped frames.
    /// Warming during skin/animation installation moves that work into loading instead.
    fn prewarm(&mut self) {
        let target = self.warmup_target.get_or_insert_with(|| {
            self.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("rbviewer warmup target"),
                size: wgpu::Extent3d {
                    width: 8,
                    height: 8,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: self.config.format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
            })
        });
        let view = target.create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("rbviewer warmup"),
            });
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
                label: Some("rbviewer warmup"),
                color_attachments: &[attachment],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_vertex_buffer(0, self.identity_instance.slice(..));
            pass.set_bind_group(0, &self.bind_group, &[]);
            pass.draw(0..3, 0..1);
            pass.set_bind_group(0, &self.ready_letters, &[]);
            pass.draw(0..3, 0..1);

            if let Some(pipelines) = &self.animation_pipelines {
                pass.set_vertex_buffer(0, self.warmup_vertices.slice(..));
                pass.set_vertex_buffer(1, self.identity_instance.slice(..));
                pass.set_bind_group(0, &self.bind_group, &[]);
                for pipeline in pipelines {
                    pass.set_pipeline(pipeline);
                    pass.draw(0..3, 0..1);
                }
                pass.set_pipeline(&pipelines[0]);
                for layer in self.animations.values() {
                    layer.for_each_bind_group(|group| {
                        pass.set_bind_group(0, group, &[]);
                        pass.draw(0..3, 0..1);
                    });
                }
            }
        }
        self.queue.submit(Some(encoder.finish()));
    }

    pub fn set_animations_enabled(&mut self, state: FeatureState) {
        self.animations_enabled = state.is_enabled();
    }

    pub fn ready_frames(&self) -> i32 {
        self.animations
            .get(&(crate::animation::Role::Ready as u32))
            .filter(|_| self.animations_enabled)
            .map_or(rbviewer_core::playback::BUILTIN_READY_FRAMES, |layer| {
                layer.duration() as i32
            })
    }

    /// Swapchain depth (frames the presenter may queue). The default is 2; a latency-sensitive
    /// player may lower it to 1 where the platform allows. Reconfigures the surface.
    pub fn set_maximum_frame_latency(&mut self, frames: u32) {
        let frames = frames.clamp(1, 3);
        if self.config.desired_maximum_frame_latency != frames {
            self.config.desired_maximum_frame_latency = frames;
            self.surface.configure(&self.device, &self.config);
        }
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        if width == 0 || height == 0 {
            return;
        }
        let limit = self.device.limits().max_texture_dimension_2d;
        let width = width.min(limit);
        let height = height.min(limit);
        if width == self.config.width && height == self.config.height {
            return;
        }
        self.config.width = width;
        self.config.height = height;
        self.surface.configure(&self.device, &self.config);
    }

    pub fn has_animation(&self, role: crate::animation::Role) -> bool {
        self.animation_frames(role) > 0
    }

    pub fn animation_frames(&self, role: crate::animation::Role) -> usize {
        self.animations
            .get(&(role as u32))
            .filter(|_| {
                self.animations_enabled
                    && (role.slot() == "ui.chrome"
                        || self
                            .skin
                            .as_ref()
                            .filter(|_| self.skin_enabled)
                            .is_none_or(|s| s.style.movie(role).is_some()))
            })
            .map_or(0, animation::AnimationLayer::duration)
    }
}
