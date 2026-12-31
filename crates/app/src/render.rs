//! 用 wgpu 把图形画到任意目标上，不涉及窗口。
use crate::scene::{Shape, FEET, HEIGHT, MAX_SHAPES, WIDTH};
use std::error::Error;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

pub const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Bgra8Unorm;
const UNIFORM_FLOATS: usize = 4 + MAX_SHAPES * 12;

pub struct Gpu {
    pub device: wgpu::Device,
    queue: wgpu::Queue,
    pipeline: wgpu::RenderPipeline,
    uniforms: wgpu::Buffer,
    bindings: wgpu::BindGroup,
    failed: Arc<AtomicBool>,
    /// 显卡名称，写日志用。
    pub name: String,
}

/// 给定缩放比例下画布的像素大小。
pub fn canvas_size(scale: f64) -> (u32, u32) {
    ((WIDTH * scale).ceil() as u32, (HEIGHT * scale).ceil() as u32)
}

impl Gpu {
    /// 优先用省电的显卡，没有显卡时用系统自带的软件渲染。
    pub fn new(
        instance: &wgpu::Instance,
        surface: Option<&wgpu::Surface<'_>>,
    ) -> Result<(Self, wgpu::Adapter), Box<dyn Error>> {
        let pick = |force_fallback_adapter| {
            pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::LowPower,
                force_fallback_adapter,
                compatible_surface: surface,
                ..Default::default()
            }))
        };
        let adapter = pick(false).or_else(|_| pick(true))?;
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            required_limits: wgpu::Limits::downlevel_defaults(),
            memory_hints: wgpu::MemoryHints::MemoryUsage,
            ..Default::default()
        }))?;
        let failed = Arc::new(AtomicBool::new(false));
        // 驱动更新或崩溃时只做标记，由调用者重建；默认行为是直接 panic。
        let flag = failed.clone();
        device.set_device_lost_callback(move |_, _| flag.store(true, Ordering::Relaxed));
        let flag = failed.clone();
        device.on_uncaptured_error(Arc::new(move |_: wgpu::Error| flag.store(true, Ordering::Relaxed)));

        let module = device.create_shader_module(wgpu::include_wgsl!("cat.wgsl"));
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("cat"),
            layout: None,
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(FORMAT.into())],
            }),
            multiview_mask: None,
            cache: None,
        });
        let uniforms = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("scene"),
            size: (UNIFORM_FLOATS * 4) as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bindings = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("scene"),
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: uniforms.as_entire_binding() }],
        });
        let info = adapter.get_info();
        let name = format!("{} ({:?}, {:?})", info.name, info.backend, info.device_type);
        Ok((Self { device, queue, pipeline, uniforms, bindings, failed, name }, adapter))
    }

    /// 设备已丢失或出错，需要整个重建。
    pub fn failed(&self) -> bool {
        self.failed.load(Ordering::Relaxed)
    }

    fn encode(&self, target: &wgpu::Texture, shapes: &[Shape], scale: f64) -> wgpu::CommandEncoder {
        let mut data = vec![0f32; UNIFORM_FLOATS];
        let count = shapes.len().min(MAX_SHAPES);
        data[..4].copy_from_slice(&[scale as f32, count as f32, FEET.0 as f32, FEET.1 as f32]);
        for (slot, s) in data[4..].chunks_exact_mut(12).zip(shapes) {
            let numbers = [s.a.0, s.a.1, s.b.0, s.b.1, s.ra, s.rb, s.ring, f64::from(u8::from(s.body))];
            for (to, from) in slot.iter_mut().zip(numbers) {
                *to = from as f32;
            }
            slot[8..].copy_from_slice(&s.color);
        }
        let bytes: Vec<u8> = data.iter().flat_map(|f| f.to_ne_bytes()).collect();
        self.queue.write_buffer(&self.uniforms, 0, &bytes);

        let view = target.create_view(&Default::default());
        let mut encoder = self.device.create_command_encoder(&Default::default());
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("cat"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store },
            })],
            ..Default::default()
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.bindings, &[]);
        pass.draw(0..3, 0..1);
        drop(pass);
        encoder
    }

    /// 画到窗口的一帧并显示。
    pub fn present(&self, frame: wgpu::SurfaceTexture, shapes: &[Shape], scale: f64) {
        let commands = self.encode(&frame.texture, shapes, scale).finish();
        self.queue.submit([commands]);
        self.queue.present(frame);
    }

    /// 画到离屏图片，再把像素交给 `take`：每行 `宽 × 4` 字节，BGRA，预乘透明度，从上到下。
    pub fn read(&self, off: &Offscreen, shapes: &[Shape], scale: f64, take: impl FnOnce(&mut dyn Iterator<Item = &[u8]>)) -> Result<(), Box<dyn Error>> {
        let mut encoder = self.encode(&off.texture, shapes, scale);
        encoder.copy_texture_to_buffer(
            off.texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &off.buffer,
                layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(off.row), rows_per_image: None },
            },
            off.texture.size(),
        );
        self.queue.submit([encoder.finish()]);
        off.buffer.map_async(wgpu::MapMode::Read, .., |_| {});
        self.device.poll(wgpu::PollType::wait_indefinitely())?;
        {
            let bytes = off.buffer.get_mapped_range(..)?;
            let width = off.texture.width() as usize * 4;
            take(&mut bytes.chunks_exact(off.row as usize).map(|row| &row[..width]));
        }
        off.buffer.unmap();
        Ok(())
    }
}

/// 离屏图片和读回像素用的缓冲区。
pub struct Offscreen {
    texture: wgpu::Texture,
    buffer: wgpu::Buffer,
    row: u32,
}

impl Offscreen {
    pub fn new(gpu: &Gpu, (width, height): (u32, u32)) -> Self {
        let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("offscreen"),
            size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            texture_binding_view_dimension: None,
            view_formats: &[],
        });
        let row = (width * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("readback"),
            size: u64::from(row) * u64::from(height),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        Self { texture, buffer, row }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::follow::{Follower, Mouse};
    use crate::scene;

    /// 需要显卡或软件渲染驱动，所以默认跳过。设置 `CAT_CURSOR_SHOTS` 时另存图片。
    #[test]
    #[ignore = "需要可用的显卡或软件渲染驱动"]
    fn draws_a_cat_on_a_transparent_background() {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let (gpu, _) = Gpu::new(&instance, None).unwrap();
        let mouse = |x: f64| Mouse { x, ..Default::default() };
        let still = Follower::new(0.0, 0.0, 1.0, 24.0, 40.0);
        let mut poses = vec![("stand", still)];
        let mut run = Follower::new(0.0, 0.0, 1.0, 24.0, 40.0);
        (0..23).for_each(|i| run.step(0.016, &mouse(f64::from(i) * 20.0), 1.0));
        poses.push(("run", run));
        let mut left = Follower::new(0.0, 0.0, 1.0, 24.0, 40.0);
        (0..40).for_each(|i| left.step(0.016, &mouse(f64::from(i) * -20.0), 1.0));
        left.step(0.016, &Mouse { clicks: [1, 0, 0], ..mouse(-800.0) }, 1.0);
        left.step(0.15, &mouse(-800.0), 1.0);
        poses.push(("click", left));
        let mut sit = Follower::new(0.0, 0.0, 1.0, 24.0, 40.0);
        (0..200).for_each(|_| sit.step(0.016, &mouse(0.0), 1.0));
        sit.step(0.016, &Mouse { scroll: 1.0, ..mouse(0.0) }, 1.0);
        poses.push(("sit", sit));

        for scale in [1.0, 1.5] {
            let (w, h) = canvas_size(scale);
            let off = Offscreen::new(&gpu, (w, h));
            for (name, cat) in &poses {
                let mut pixels = Vec::new();
                gpu.read(&off, &scene::build(cat, scene::COLLAR_WGPU), scale, |rows| rows.for_each(|r| pixels.extend_from_slice(r))).unwrap();
                assert_eq!(pixels.len(), (w * h * 4) as usize);
                let (mut clear, mut solid) = (0, 0);
                for p in pixels.chunks_exact(4) {
                    assert!(p[0] <= p[3] && p[1] <= p[3] && p[2] <= p[3], "颜色没有预乘");
                    clear += usize::from(p[3] == 0);
                    solid += usize::from(p[3] == 255 && p[2] < 60);
                }
                let area = (w * h) as usize;
                assert!(clear > area / 2 && solid > area / 20, "{name}: {clear} {solid} / {area}");
                if let Some(dir) = std::env::var_os("CAT_CURSOR_SHOTS") {
                    // PAM：能带透明度、又不需要额外依赖的图片格式。
                    let mut file = format!("P7\nWIDTH {w}\nHEIGHT {h}\nDEPTH 4\nMAXVAL 255\nTUPLTYPE RGB_ALPHA\nENDHDR\n").into_bytes();
                    pixels.chunks_exact(4).for_each(|p| file.extend([p[2], p[1], p[0], p[3]]));
                    std::fs::write(std::path::Path::new(&dir).join(format!("{name}-{scale}.pam")), file).unwrap();
                }
            }
        }
        assert!(!gpu.failed());
    }
}
