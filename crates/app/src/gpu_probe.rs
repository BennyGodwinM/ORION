//! Test support for the opt-in frame-rate checks (MON-10.1, MON-20.2): a headless `wgpu` device,
//! on this machine the lavapipe software Vulkan driver (`/opt/lavapipe`, when no real GPU is
//! there), and an offscreen 1920 x 1080 target that egui frames or the mesh pipeline are drawn
//! into and waited for. A software rasteriser is slower than any GPU, so a frame rate that holds
//! here holds on the reference machine; a miss here is not a miss there.

use std::future::Future;
use std::sync::Arc;
use std::task::{Context, Poll, Wake, Waker};
use std::time::{Duration, Instant};

/// The offscreen target's size, the default layout size (BAS-15).
pub(crate) const TARGET: [u32; 2] = [1920, 1080];
pub(crate) const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

struct ThreadWaker(std::thread::Thread);

impl Wake for ThreadWaker {
    fn wake(self: Arc<Self>) {
        self.0.unpark();
    }
}

fn block_on<T>(future: impl Future<Output = T>) -> T {
    let mut future = std::pin::pin!(future);
    let waker = Waker::from(Arc::new(ThreadWaker(std::thread::current())));
    let mut cx = Context::from_waker(&waker);
    loop {
        if let Poll::Ready(value) = future.as_mut().poll(&mut cx) {
            return value;
        }
        std::thread::park();
    }
}

pub(crate) struct GpuProbe {
    pub adapter_name: String,
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub view: wgpu::TextureView,
    _target: wgpu::Texture,
}

impl GpuProbe {
    /// A device on the first Vulkan adapter, or `None` when there is none.
    pub(crate) fn new() -> Option<Self> {
        let icd = std::path::Path::new("/opt/lavapipe/lvp_icd.json");
        if std::env::var_os("VK_ICD_FILENAMES").is_none() && icd.exists() {
            std::env::set_var("VK_ICD_FILENAMES", icd);
        }
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::VULKAN,
            ..Default::default()
        });
        let adapter = block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            force_fallback_adapter: false,
            compatible_surface: None,
        }))?;
        let adapter_name = adapter.get_info().name;
        let (device, queue) = block_on(adapter.request_device(
            &wgpu::DeviceDescriptor {
                label: Some("gpu_probe"),
                required_features: wgpu::Features::empty(),
                required_limits: wgpu::Limits::default(),
            },
            None,
        ))
        .ok()?;
        let target = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("gpu_probe_target"),
            size: wgpu::Extent3d {
                width: TARGET[0],
                height: TARGET[1],
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = target.create_view(&wgpu::TextureViewDescriptor::default());
        Some(Self {
            adapter_name,
            device,
            queue,
            view,
            _target: target,
        })
    }

    /// The offscreen target (for reading a picture back).
    pub(crate) fn target_texture(&self) -> &wgpu::Texture {
        &self._target
    }

    /// Waits until everything submitted so far has been drawn.
    pub(crate) fn wait(&self) {
        self.device.poll(wgpu::Maintain::Wait);
    }

    /// Tessellates `output`, uploads it and submits the draw of one egui frame into the target,
    /// without waiting for the device; the time that took (ORION's side of the frame).
    pub(crate) fn egui_frame_to_submit(
        &self,
        renderer: &mut egui_wgpu::Renderer,
        ctx: &egui::Context,
        output: &mut egui::FullOutput,
    ) -> Duration {
        let started = Instant::now();
        let jobs = ctx.tessellate(std::mem::take(&mut output.shapes), output.pixels_per_point);
        for (id, delta) in &output.textures_delta.set {
            renderer.update_texture(&self.device, &self.queue, *id, delta);
        }
        let screen = egui_wgpu::ScreenDescriptor {
            size_in_pixels: TARGET,
            pixels_per_point: output.pixels_per_point,
        };
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        let extra =
            renderer.update_buffers(&self.device, &self.queue, &mut encoder, &jobs, &screen);
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("gpu_probe_egui"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            renderer.render(&mut pass, &jobs, &screen);
        }
        self.queue
            .submit(extra.into_iter().chain(std::iter::once(encoder.finish())));
        for id in std::mem::take(&mut output.textures_delta.free) {
            renderer.free_texture(&id);
        }
        started.elapsed()
    }
}
