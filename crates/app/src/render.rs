//! 用 wgpu 把图形画到任意目标上，不涉及窗口。
use crate::perf::{self, Phase};
use crate::scene::Scene;
use cat_effects::{FontData, FontSet};
use cat_render::{Renderer, Skin, View};
use std::error::Error;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

pub const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Bgra8Unorm;

pub struct Gpu {
    pub device: wgpu::Device,
    queue: wgpu::Queue,
    renderer: Renderer,
    skin: Option<(String, Skin)>,
    blend: wgpu::util::TextureBlitter,
    blend_behind: wgpu::util::TextureBlitter,
    effect: Option<wgpu::Texture>,
    fonts: FontSet,
    failed: Arc<AtomicBool>,
    /// 显卡名称，写日志用。
    pub name: String,
}

/// 给定缩放比例下画布的像素大小。
pub fn canvas_size(scale: f64) -> (u32, u32) {
    ((cat_core::CANVAS.0 as f64 * scale).ceil() as u32, (cat_core::CANVAS.1 as f64 * scale).ceil() as u32)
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
            // 测量时才需要；显卡不支持就不测这一项。
            required_features: if perf::on() {
                adapter.features() & wgpu::Features::TIMESTAMP_QUERY
            } else {
                wgpu::Features::empty()
            },
            memory_hints: wgpu::MemoryHints::MemoryUsage,
            ..Default::default()
        }))?;
        let failed = Arc::new(AtomicBool::new(false));
        // 驱动更新或崩溃时只做标记，由调用者重建；默认行为是直接 panic。
        let flag = failed.clone();
        device.set_device_lost_callback(move |_, _| flag.store(true, Ordering::Relaxed));
        let flag = failed.clone();
        device.on_uncaptured_error(Arc::new(move |_: wgpu::Error| flag.store(true, Ordering::Relaxed)));

        let mut renderer = Renderer::new(&device, &queue, FORMAT);
        if perf::on() {
            renderer.measure();
        }
        let blend = wgpu::util::TextureBlitterBuilder::new(&device, FORMAT)
            .blend_state(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING)
            .build();
        const DST_OVER: wgpu::BlendComponent = wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::OneMinusDstAlpha,
            dst_factor: wgpu::BlendFactor::One,
            operation: wgpu::BlendOperation::Add,
        };
        let blend_behind = wgpu::util::TextureBlitterBuilder::new(&device, FORMAT)
            .blend_state(wgpu::BlendState { color: DST_OVER, alpha: DST_OVER })
            .build();
        let mut fonts = FontSet::new();
        if let Some(dir) = std::env::var_os("WINDIR") {
            for name in ["arialbd.ttf", "msyhbd.ttc"] {
                if let Ok(font) = FontData::from_file(std::path::Path::new(&dir).join("Fonts").join(name), 0) {
                    fonts.push(font);
                }
            }
        }
        let info = adapter.get_info();
        let name = format!("{} ({:?}, {:?})", info.name, info.backend, info.device_type);
        Ok((
            Self { device, queue, renderer, blend, blend_behind, skin: None, effect: None, fonts, failed, name },
            adapter,
        ))
    }

    /// 设备已丢失或出错，需要整个重建。
    pub fn failed(&self) -> bool {
        self.failed.load(Ordering::Relaxed)
    }

    /// 新得到的显卡耗时，毫秒。
    pub fn timings(&self) -> Vec<f32> {
        self.renderer.timings()
    }

    fn draw(&mut self, target: &wgpu::Texture, scene: &Scene, scale: f64) -> Result<(), Box<dyn Error>> {
        let c = scene.character;
        if self.skin.as_ref().is_none_or(|(id, _)| id != &c.id) {
            self.skin = Some((c.id.clone(), self.renderer.load(c)?));
        }
        let drawing = scene.draw();
        let view = target.create_view(&Default::default());
        let scale = scale as f32;
        self.renderer.draw(
            &drawing,
            &self.skin.as_ref().unwrap().1,
            &view,
            View { scale, origin: [0., 0.], height: target.height() },
        );
        let input = scene.effect(&drawing);
        let size = target.size();
        let viewport = cat_effects::RenderTarget::new(scale).with_size(size.width, size.height);
        let (keyboard, toy, effect) = perf::time(Phase::Effects, || {
            (
                scene.keyboard().map(|kb| (true, cat_effects::render_keyboard(&kb, viewport))),
                scene.toy().map(|toy| (false, cat_effects::render_toy(&toy, viewport))),
                cat_effects::is_effect_visible(&input)
                    .then(|| (false, cat_effects::render_effect(&input, &self.fonts, viewport))),
            )
        });
        // 小键盘用 DST_OVER 画在角色下层（前爪压在键帽上）；玩具与特效画在上层。
        for (behind, image) in keyboard.into_iter().chain(toy).chain(effect) {
            if self.effect.as_ref().is_none_or(|tex| tex.size() != size) {
                self.effect = Some(self.device.create_texture(&wgpu::TextureDescriptor {
                    label: Some("effects"),
                    size,
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: wgpu::TextureFormat::Rgba8Unorm,
                    usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                    view_formats: &[],
                    texture_binding_view_dimension: None,
                }));
            }
            let tex = self.effect.as_ref().unwrap();
            self.queue.write_texture(
                tex.as_image_copy(),
                &image.data,
                wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(4 * size.width), rows_per_image: None },
                size,
            );
            let mut encoder = self.device.create_command_encoder(&Default::default());
            let blitter = if behind { &self.blend_behind } else { &self.blend };
            blitter.copy(&self.device, &mut encoder, &tex.create_view(&Default::default()), &view);
            self.queue.submit([encoder.finish()]);
        }
        Ok(())
    }

    pub fn present(&mut self, frame: wgpu::SurfaceTexture, scene: &Scene, scale: f64) -> Result<(), Box<dyn Error>> {
        perf::time(Phase::Draw, || self.draw(&frame.texture, scene, scale))?;
        perf::time(Phase::Present, || self.queue.present(frame));
        Ok(())
    }

    /// 画到离屏图片，再把像素交给 `take`：每行 `宽 × 4` 字节，BGRA，预乘透明度，从上到下。
    pub fn read(
        &mut self,
        off: &Offscreen,
        scene: &Scene,
        scale: f64,
        take: impl FnOnce(&mut dyn Iterator<Item = &[u8]>),
    ) -> Result<(), Box<dyn Error>> {
        perf::time(Phase::Draw, || self.draw(&off.texture, scene, scale))?;
        perf::time(Phase::Present, || self.read_back(off, take))
    }

    fn read_back(
        &self,
        off: &Offscreen,
        take: impl FnOnce(&mut dyn Iterator<Item = &[u8]>),
    ) -> Result<(), Box<dyn Error>> {
        let mut encoder = self.device.create_command_encoder(&Default::default());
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
    use cat_core::Act;

    #[test]
    #[ignore = "需要可用的显卡或软件渲染驱动"]
    fn composites_every_skin_on_transparent_pixels() {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let (mut gpu, _) = Gpu::new(&instance, None).unwrap();
        for scale in [0.72, 1.08] {
            let size = canvas_size(scale);
            let off = Offscreen::new(&gpu, size);
            for c in cat_core::builtins() {
                let mut scene = Scene::new(&c, 1, &Default::default());
                scene.cat.state.play(Act::LeftPaw, true);
                scene.cat.state.t = 0.18;
                let mut pixels = Vec::new();
                gpu.read(&off, &scene, scale, |rows| rows.for_each(|r| pixels.extend_from_slice(r))).unwrap();
                assert_eq!(pixels.len(), (size.0 * size.1 * 4) as usize);
                assert!(pixels.chunks_exact(4).all(|p| p[..3].iter().all(|v| *v <= p[3])));
                assert!(pixels.chunks_exact(4).filter(|p| p[3] == 0).count() > pixels.len() / 8);
                assert!(pixels.chunks_exact(4).filter(|p| p[3] == 255).count() > 500, "{}", c.id);
                // 落爪时仍在淡出的玩具应出现在最终合成结果中。
                scene.cat.state.toy_show = 0.8;
                let mut with_toy = Vec::new();
                gpu.read(&off, &scene, scale, |rows| rows.for_each(|r| with_toy.extend_from_slice(r))).unwrap();
                assert!(pixels != with_toy, "{}", c.id);
                assert!(!gpu.failed());
            }
        }
    }
}
