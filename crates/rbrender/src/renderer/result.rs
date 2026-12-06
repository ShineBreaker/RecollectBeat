use super::Instance;
use crate::animation::Role;

/// A transparent presentation surface over the host UI. It shares the field's
/// device, pipelines and installed animation textures.
pub struct MovieSurface {
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    quad: wgpu::Buffer,
}

impl MovieSurface {
    pub fn new(
        renderer: &super::Renderer,
        surface: wgpu::Surface<'static>,
        width: u32,
        height: u32,
    ) -> Result<Self, String> {
        let caps = surface.get_capabilities(&renderer.adapter);
        if !caps.formats.contains(&renderer.config.format) {
            return Err("overlay does not support the field surface format".into());
        }
        let alpha_mode = movie_alpha(&caps)?;
        let config = wgpu::SurfaceConfiguration {
            width: width.max(1),
            height: height.max(1),
            alpha_mode,
            ..renderer.config.clone()
        };
        surface.configure(&renderer.device, &config);
        let quad = renderer.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("UI movie quad"),
            size: size_of::<Instance>() as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Ok(Self {
            surface,
            config,
            quad,
        })
    }

    pub fn present(
        &mut self,
        renderer: &super::Renderer,
        role: Role,
        tick: i32,
        width: u32,
        height: u32,
        difficulty: rbviewer_core::Difficulty,
    ) -> Result<bool, String> {
        let (w, h) = (width.max(1), height.max(1));
        if (w, h) != (self.config.width, self.config.height) {
            self.config.width = w;
            self.config.height = h;
            self.surface.configure(&renderer.device, &self.config);
        }
        renderer.present_movie(
            &self.surface,
            &self.config,
            &self.quad,
            role,
            tick,
            difficulty,
            matches!(role, Role::ResultClearEntrance | Role::ResultFailedEntrance),
        )
    }
}

fn movie_alpha(caps: &wgpu::SurfaceCapabilities) -> Result<wgpu::CompositeAlphaMode, String> {
    use wgpu::CompositeAlphaMode::{Inherit, PreMultiplied};
    [PreMultiplied, Inherit]
        .into_iter()
        .find(|mode| caps.alpha_modes.contains(mode))
        .ok_or_else(|| "movie surface does not support compositing".into())
}

impl super::Renderer {
    pub fn enable_transparent_surface(&mut self) -> Result<(), String> {
        self.config.alpha_mode = movie_alpha(&self.surface.get_capabilities(&self.adapter))?;
        self.surface.configure(&self.device, &self.config);
        Ok(())
    }

    /// A menu movie has its own viewport and can run before a song is loaded.
    pub fn render_card_selection(&self, tick: i32) -> Result<(), String> {
        self.present_movie(
            &self.surface,
            &self.config,
            self.instance_buffer.buffer(),
            Role::CardSelect,
            tick,
            rbviewer_core::Difficulty::Basic,
            false,
        )
        .map(|_| ())
    }

    #[allow(clippy::too_many_arguments)]
    fn present_movie(
        &self,
        surface: &wgpu::Surface<'_>,
        config: &wgpu::SurfaceConfiguration,
        quad_buffer: &wgpu::Buffer,
        role: Role,
        tick: i32,
        difficulty: rbviewer_core::Difficulty,
        cover: bool,
    ) -> Result<bool, String> {
        use bytemuck::Zeroable;
        let (Some(layer), Some(pipelines)) = (
            self.animations.get(&(role as u32)),
            self.animation_pipelines.as_ref(),
        ) else {
            return Ok(false);
        };
        let (w, h) = (config.width, config.height);
        let texture = match surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(t)
            | wgpu::CurrentSurfaceTexture::Suboptimal(t) => t,
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                surface.configure(&self.device, config);
                return Ok(false);
            }
            wgpu::CurrentSurfaceTexture::Occluded | wgpu::CurrentSurfaceTexture::Timeout => {
                return Ok(false)
            }
            wgpu::CurrentSurfaceTexture::Validation => {
                return Err("overlay surface acquisition failed".into())
            }
        };
        // Fill the viewport uniformly so the authored full-screen scrim also
        // covers the margins on taller / wider Android screens.
        let sx = w as f32 / layer.size[0];
        let sy = h as f32 / layer.size[1];
        let scale = if cover { sx.max(sy) } else { sx.min(sy) };
        let quad = Instance {
            half: [
                scale * layer.size[0] / w as f32,
                scale * layer.size[1] / h as f32,
            ],
            color: [1.0; 4],
            rotation_cos: 1.0,
            ..Instance::zeroed()
        };
        let globals = super::Globals {
            scale: [1.0, -1.0],
            offset: [0.0; 2],
        };
        self.queue
            .write_buffer(&self.globals, 0, bytemuck::bytes_of(&globals));
        self.queue
            .write_buffer(quad_buffer, 0, bytemuck::bytes_of(&quad));
        let view = texture.texture.create_view(&Default::default());
        let mut encoder = self.device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("UI movie"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    depth_slice: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            pass.set_vertex_buffer(1, quad_buffer.slice(..));
            layer.draw(&mut pass, pipelines, tick, self.half_red, difficulty);
        }
        self.queue.submit(Some(encoder.finish()));
        self.queue.present(texture);
        Ok(true)
    }
}
