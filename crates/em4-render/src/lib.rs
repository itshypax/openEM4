//! wgpu renderers: the empty picture behind the menu and the world renderer.
pub mod camera;
mod memory;
pub mod world;
use std::sync::Arc;
use winit::window::Window;

/// Window surface and device, shared by the renderers in this crate.
pub(crate) struct Gpu {
    pub(crate) surface: wgpu::Surface<'static>, pub(crate) device: wgpu::Device,
    pub(crate) queue: wgpu::Queue, pub(crate) config: wgpu::SurfaceConfiguration,
}
impl Gpu {
    /// `wanted` features are enabled only where the adapter has them.
    pub(crate) async fn new(window: Arc<Window>, wanted: wgpu::Features) -> Result<Self, String> {
        let size = window.inner_size();
        // To ask every interface which cards it knows takes DirectX seconds, and Vulkan would be taken in the end.
        let (surface, adapter) = match Self::card(&window, wgpu::Backends::VULKAN).await {
            Ok(card) => card,
            Err(_) => Self::card(&window, wgpu::Backends::all()).await?,
        };
        let (device, queue) = adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("openEM4 device"), required_features: adapter.features() & wanted,
            // The floor of the largest maps has 1024 tiles, four times what every card has to take.
            required_limits: wgpu::Limits { max_texture_array_layers: adapter.limits().max_texture_array_layers, ..Default::default() },
        }, None).await.map_err(|e| e.to_string())?;
        log::info!("GPU: {}", adapter.get_info().name);
        let caps = surface.get_capabilities(&adapter);
        let format = caps.formats.iter().copied().find(|f| f.is_srgb()).unwrap_or(caps.formats[0]);
        // Hot air bends a copy of the picture, which not every window lets one take.
        let usage = wgpu::TextureUsages::RENDER_ATTACHMENT | caps.usages & wgpu::TextureUsages::COPY_SRC;
        let config = wgpu::SurfaceConfiguration { usage,
            format, width: size.width.max(1), height: size.height.max(1),
            present_mode: wgpu::PresentMode::Fifo, alpha_mode: caps.alpha_modes[0],
            view_formats: vec![], desired_maximum_frame_latency: 2 };
        surface.configure(&device, &config);
        // A window is white until its first picture, and that of a map takes seconds.
        if let Ok(frame) = surface.get_current_texture() {
            let view = frame.texture.create_view(&Default::default());
            let mut encoder = device.create_command_encoder(&Default::default());
            encoder.begin_render_pass(&wgpu::RenderPassDescriptor { label: Some("black"), color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &view, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store } })], ..Default::default() });
            queue.submit([encoder.finish()]);
            frame.present();
        }
        Ok(Self { surface, device, queue, config })
    }
    async fn card(window: &Arc<Window>, backends: wgpu::Backends) -> Result<(wgpu::Surface<'static>, wgpu::Adapter), String> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor { backends, ..Default::default() });
        let surface = instance.create_surface(window.clone()).map_err(|e| e.to_string())?;
        let adapter = instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: Some(&surface), force_fallback_adapter: false,
        }).await.ok_or("No suitable GPU adapter found")?;
        // A card that only counts with the processor is worse than a real one behind another interface.
        if backends == wgpu::Backends::VULKAN && adapter.get_info().device_type == wgpu::DeviceType::Cpu { return Err("only drawn by the processor".into()); }
        Ok((surface, adapter))
    }
    pub(crate) fn resize(&mut self, width: u32, height: u32) {
        self.config.width = width; self.config.height = height;
        self.surface.configure(&self.device, &self.config);
    }
}
/// An empty picture for others to draw on.
pub struct Renderer { gpu: Gpu }
impl Renderer {
    pub async fn new(window: Arc<Window>) -> Result<Self, String> {
        Ok(Self { gpu: Gpu::new(window, wgpu::Features::empty()).await? })
    }
    pub fn device(&self) -> &wgpu::Device { &self.gpu.device }
    pub fn format(&self) -> wgpu::TextureFormat { self.gpu.config.format }
    pub fn size(&self) -> (u32, u32) { (self.gpu.config.width, self.gpu.config.height) }
    pub fn resize(&mut self, width: u32, height: u32) {
        if width == 0 || height == 0 { return; }
        self.gpu.resize(width, height);
    }
    pub fn render(&mut self, overlay: impl FnOnce(&wgpu::Device, &wgpu::Queue, &mut wgpu::CommandEncoder, &wgpu::TextureView)) -> Result<(), wgpu::SurfaceError> {
        let frame = self.gpu.surface.get_current_texture()?;
        let view = frame.texture.create_view(&Default::default());
        let mut encoder = self.gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("openEM4 frame") });
        encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("clear"), color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &view, resolve_target: None, ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store,
                },
            })], depth_stencil_attachment: None, timestamp_writes: None, occlusion_query_set: None,
        });
        overlay(&self.gpu.device, &self.gpu.queue, &mut encoder, &view);
        self.gpu.queue.submit(Some(encoder.finish())); frame.present(); Ok(())
    }
}
