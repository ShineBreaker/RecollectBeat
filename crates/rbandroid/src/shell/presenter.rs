use super::*;

/// What the render thread currently presents to. Dropped before the window reference is released.
pub(super) struct Presenter {
    pub(super) movies: [Option<(rbrender::MovieSurface, NativeWindow)>; RESULT_SURFACES],
    pub(super) movie_failed: [bool; RESULT_SURFACES],
    pub(super) instance: wgpu::Instance,
    pub(super) renderer: Renderer,
    /// Keeps the acquired native window alive while the surface reference uses it.
    _window: NativeWindow,
    width: u32,
    height: u32,
    /// A choreographer callback is outstanding; none is posted until it fires.
    pub(super) posted: bool,
    /// [`SKIN_GENERATION`] currently uploaded to this presenter.
    pub(super) skin_generation: u64,
    /// [`ANIMATIONS_GENERATION`] currently uploaded to this presenter.
    animations_generation: u64,
}

/// The caller must keep an acquired native window alive until the returned surface drops.
// SAFETY: The caller owns the `NativeWindow` reference until the resulting surface is dropped.
unsafe fn window_surface(
    instance: &wgpu::Instance,
    window: &NativeWindow,
) -> Result<wgpu::Surface<'static>, String> {
    let target = wgpu::SurfaceTargetUnsafe::RawHandle {
        raw_display_handle: Some(wgpu::rwh::RawDisplayHandle::Android(
            wgpu::rwh::AndroidDisplayHandle::new(),
        )),
        raw_window_handle: wgpu::rwh::RawWindowHandle::AndroidNdk(
            wgpu::rwh::AndroidNdkWindowHandle::new(window.ptr().cast()),
        ),
    };
    // SAFETY: The caller keeps `window` alive until the returned surface is dropped.
    unsafe { instance.create_surface_unsafe(target) }.map_err(|e| format!("surface: {e}"))
}

/// Visible cards share the menu GPU and the cabinet's 80-step clock.
/// The surface must drop before its native window.
pub(super) struct CardWindow {
    movie: Option<rbrender::MovieSurface>,
    window: NativeWindow,
    role: Role,
    animation: CardAnimation,
    origin: u128,
    last: Option<(i32, u32, u32)>,
}

#[derive(Clone, Copy)]
pub(super) enum CardAnimation {
    Playing,
    Still,
}

impl CardAnimation {
    fn is_playing(self) -> bool {
        matches!(self, Self::Playing)
    }
}

impl CardWindow {
    pub(super) fn new(
        window: NativeWindow,
        role: Role,
        animation: CardAnimation,
        origin: u128,
    ) -> Self {
        Self {
            movie: None,
            window,
            role,
            animation,
            origin,
            last: None,
        }
    }

    pub(super) fn reset(&mut self) {
        self.movie = None;
        self.last = None;
    }

    pub(super) fn present(&mut self, p: &Presenter, frame_time: u128) -> Result<(), String> {
        let w = self.window.width().max(1) as u32;
        let h = self.window.height().max(1) as u32;
        let tick = (frame_time.saturating_sub(self.origin) * 60 / 1_000_000_000)
            .min(i32::MAX as u128) as i32;
        let step = if matches!(self.role, Role::CardSelect | Role::SelectDifficultyLight) {
            tick
        } else if self.animation.is_playing() {
            tick % 80
        } else {
            0
        };
        if self.last == Some((step, w, h)) {
            return Ok(());
        }
        if self.movie.is_none() {
            // SAFETY: `self.window` outlives `self.movie`, whose surface uses its native handle.
            let surface = unsafe { window_surface(&p.instance, &self.window) }?;
            self.movie = Some(rbrender::MovieSurface::new(&p.renderer, surface, w, h)?);
        }
        if let Some(movie) = self.movie.as_mut() {
            // Static cards also retry a missed acquisition on the next vsync.
            if movie.present(
                &p.renderer,
                self.role,
                step,
                w,
                h,
                rbviewer_core::Difficulty::Basic,
            )? {
                self.last = Some((step, w, h));
            }
        }
        Ok(())
    }
}

impl Presenter {
    pub(super) fn new(window: NativeWindow) -> Result<Presenter, String> {
        let width = window.width().max(1) as u32;
        let height = window.height().max(1) as u32;
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::VULKAN | wgpu::Backends::GL,
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        });
        // The renderer is dropped before its acquired native window.
        // SAFETY: `_window` is moved into the presenter after renderer construction and outlives it.
        let surface = unsafe { window_surface(&instance, &window) }?;
        let mut renderer =
            Renderer::new(&instance, surface, width, height).map_err(|e| e.to_string())?;
        // Present as soon as the compositor is ready; the render loop already paces itself on
        // `AChoreographer`, so a second queued frame only adds display latency.
        renderer.set_maximum_frame_latency(1);
        // Width-first fit centres the field when vertical slack remains (typical portrait
        // phones) and falls back to a bottom-aligned crop when the field overflows, so the
        // local judgement line is never cut off in either case. Touch conversion in
        // session.rs uses the same inverse mapping.
        renderer.set_fit(rbviewer_core::layout::Fit::WidthFirst);
        info!(
            "presenter ready: {} on {}x{}",
            renderer.backend(),
            width,
            height
        );
        Ok(Presenter {
            movies: std::array::from_fn(|_| None),
            movie_failed: [false; RESULT_SURFACES],
            instance,
            renderer,
            _window: window,
            width,
            height,
            posted: false,
            skin_generation: 0,
            animations_generation: 0,
        })
    }

    pub(super) fn set_result_surface(&mut self, slot: usize, window: Option<&NativeWindow>) {
        self.movies[slot] = None;
        let Some(window) = window else { return };
        // The tuple owns a window reference and drops its surface first.
        // SAFETY: The stored movie owns a cloned window and is dropped before that window.
        let result = unsafe { window_surface(&self.instance, window) }.and_then(|surface| {
            rbrender::MovieSurface::new(
                &self.renderer,
                surface,
                window.width().max(1) as u32,
                window.height().max(1) as u32,
            )
        });
        match result {
            Ok(movie) => {
                self.movies[slot] = Some((movie, window.clone()));
                self.movie_failed[slot] = false;
            }
            Err(e) => {
                self.movie_failed[slot] = true;
                error!("result surface: {e}");
            }
        }
    }

    pub(super) fn attach_session(&mut self, session: &mut Session) {
        let (width, height) = self.size();
        session.set_surface(width, height);
        let rings = match session.difficulty() {
            "b" | "m" => vec![128.0, 640.0],
            _ => vec![128.0, 384.0, 640.0],
        };
        self.renderer.set_ring_xs(rings);
        self.renderer.set_player_side(session.player_side());
        session.set_perspective(self.renderer.perspective());
    }

    pub(super) fn post_frame(&mut self, choreographer: *mut AChoreographer) {
        if self.posted {
            return;
        }
        // SAFETY: `choreographer` is the process-lifetime instance obtained on this thread; the
        // callback only publishes the frame timestamp and reads no pointer state.
        unsafe {
            AChoreographer_postFrameCallback64(
                choreographer,
                Some(frame_callback),
                std::ptr::null_mut(),
            )
        };
        self.posted = true;
    }

    pub(super) fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    pub(super) fn set_surface_size(&mut self, width: u32, height: u32) {
        let width = width.max(1);
        let height = height.max(1);
        if (width, height) != (self.width, self.height) {
            self.renderer.resize(width, height);
            self.width = width;
            self.height = height;
        }
    }

    /// Draw one frame; returns whether it reached the surface (`Renderer::render`'s success).
    pub(super) fn render(
        &mut self,
        scene: Option<&Scene>,
        opponent: RenderOpponentVisibility,
    ) -> bool {
        self.renderer.render(scene, opponent)
    }

    pub(super) fn install_animation_assets(&mut self, source: &AnimationSource, generation: u64) {
        let started = std::time::Instant::now();
        self.renderer.clear_animation_layers();
        let mut roles = 0usize;
        for archive in source.archives() {
            let assets = match crate::skin::decode_archive_assets(archive, &|role| {
                !Role::MENU_MOVIES.contains(&role)
            }) {
                Ok(assets) => assets,
                Err(message) => {
                    error!("animation archive {} rejected: {message}", archive.archive);
                    continue;
                }
            };
            if assets.is_empty() {
                continue;
            }
            roles += assets.len();
            if let Err(message) = self.renderer.append_animation_layers(&assets, |_| true) {
                error!(
                    "animation archive {} upload failed: {message}",
                    archive.archive
                );
            }
        }
        self.renderer.finish_animation_layers();
        self.animations_generation = generation;
        info!(
            "animation layers synced: {roles} roles in {:.1} ms",
            started.elapsed().as_secs_f64() * 1000.0
        );
    }

    /// Install assets deferred during play once the session reaches a safe boundary.
    pub(super) fn sync_animation_assets(&mut self) {
        let generation = ANIMATIONS_GENERATION.load(Ordering::Acquire);
        if self.animations_generation == generation {
            return;
        }
        let source = ANIMATIONS.lock().ok().and_then(|guard| guard.clone());
        if let Some(source) = source {
            self.install_animation_assets(&source, generation);
        } else {
            self.animations_generation = generation;
        }
    }

    /// Apply any skin or animation sets deferred while a session was active.
    pub(super) fn sync_deferred_assets(&mut self) {
        let generation = SKIN_GENERATION.load(Ordering::Acquire);
        if self.skin_generation != generation {
            let started = std::time::Instant::now();
            install_skin(self);
            if self.skin_generation == generation {
                info!(
                    "skin atlas synced in {:.1} ms",
                    started.elapsed().as_secs_f64() * 1000.0
                );
            }
        }
        self.sync_animation_assets();
    }
}
