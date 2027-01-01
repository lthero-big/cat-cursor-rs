//! 用 wgpu 把图形画到任意目标上，不涉及窗口。
use crate::fonts::Fonts;
use crate::perf::{self, Phase};
use crate::scene::Scene;
use cat_effects::{Canvas, Painted};
use cat_render::device::{self, Fault, Opened};
use cat_render::{Layer, Layers, Renderer, Skin, View};
use std::error::Error;

pub const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Bgra8Unorm;

pub struct Gpu {
    pub device: wgpu::Device,
    queue: wgpu::Queue,
    renderer: Renderer,
    skin: Option<(u64, Skin)>,
    /// 和角色一起显示的小图，以及画它们的画布。
    layers: Layers,
    keyboard: Canvas,
    toy: Canvas,
    effect: Canvas,
    fonts: Fonts,
    fault: Fault,
    /// 显卡名称，写日志用。
    pub name: String,
}

/// 一块能放下整张画布的画面。脚底总在同一个像素上，所以换大小时画面不用移动，也不用重建。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Frame {
    /// 宽和高，像素。
    pub size: (u32, u32),
    /// 脚底离左边和上边多远，像素。
    pub feet: (u32, u32),
}

impl Frame {
    /// 角色不大于 `scale` 时都放得下。
    pub fn new(scale: f64) -> Self {
        let up = |v: f32| (f64::from(v) * scale).ceil() as u32;
        let ((w, h), (x, y)) = (cat_core::CANVAS, cat_core::ORIGIN);
        let feet = (up(x), up(h - y));
        Self { size: (feet.0 + up(w - x), feet.1 + up(y)), feet }
    }

    /// 画布左下角离画面左边和下边多远，像素。
    fn margin(&self, scale: f64) -> (f64, f64) {
        let (x, y) = cat_core::ORIGIN;
        (f64::from(self.feet.0) - f64::from(x) * scale, f64::from(self.size.1 - self.feet.1) - f64::from(y) * scale)
    }
}

impl Gpu {
    /// 优先用省电的显卡，没有显卡时用系统自带的软件渲染。
    pub fn new(instance: &wgpu::Instance, measure: bool) -> Result<(Self, wgpu::Adapter), Box<dyn Error>> {
        // 测量时才需要；显卡不支持就不测这一项。
        let wanted = if measure { wgpu::Features::TIMESTAMP_QUERY } else { wgpu::Features::empty() };
        let Opened { adapter, device, queue, fault, name } = device::open(instance, None, false, wanted)?;

        let mut renderer = Renderer::new(&device, &queue, FORMAT);
        if measure {
            renderer.measure();
        }
        Ok((
            Self {
                device,
                queue,
                renderer,
                layers: Layers::default(),
                keyboard: Canvas::default(),
                toy: Canvas::default(),
                effect: Canvas::default(),
                fonts: Fonts::system(),
                skin: None,
                fault,
                name,
            },
            adapter,
        ))
    }

    /// 设备丢失或出错的原因。有值时需要整个重建。
    pub fn fault(&self) -> Option<String> {
        self.fault.get()
    }

    /// 启动预热线程中开启同步创建扩展管线，回到桌面主线程前再改回异步避免换装卡顿。
    pub fn set_sync_extras(&mut self, sync: bool) {
        self.renderer.set_sync_extras(sync);
    }

    /// 新得到的显卡耗时，毫秒。
    pub fn timings(&self) -> Vec<f32> {
        self.renderer.timings()
    }

    /// `target` 的大小要与 `frame` 相同，角色不能超出 `frame` 放得下的大小。
    fn draw(&mut self, target: &wgpu::Texture, frame: &Frame, scene: &Scene, scale: f64) -> Result<(), Box<dyn Error>> {
        let c = &scene.character;
        if self.skin.as_ref().is_none_or(|(id, _)| *id != scene.skin_id) {
            let loaded = self.renderer.load(c)?;
            self.skin = Some((scene.skin_id, loaded));
        }
        let drawing = scene.draw();
        let (left, below) = frame.margin(scale);
        let input = scene.effect(&drawing);
        // 小图只画画布那么大，与画面多大无关；从整像素开始，不足一个像素的部分算进画布的偏移。
        let (width, height) = {
            let ((w, h), pixels) =
                (cat_core::CANVAS, |from: f64, v: f32| (from.fract() + f64::from(v) * scale).ceil() as u32);
            (pixels(left, w), pixels(below, h))
        };
        let at = [left as i32, frame.size.1 as i32 - below as i32 - height as i32];
        let viewport = cat_effects::RenderTarget::new(scale as f32)
            .with_offset((-left.fract() / scale) as f32, (-below.fract() / scale) as f32)
            .with_size(width, height);
        let fonts = self.fonts.get(match input.kind {
            cat_effects::EffectKind::Meow => input.text,
            // 睡着一会儿才冒出 Z，提前开始读字体
            cat_effects::EffectKind::Sleep => "Z",
            _ => "",
        });
        // 中断玩耍时玩具仍在淡出，落爪等特效应能同时显示。
        let (keyboard, toy, effect) = perf::time(Phase::Effects, || {
            let visible = cat_effects::is_effect_visible(&input);
            (
                scene.keyboard().and_then(|keyboard| self.keyboard.keyboard(&keyboard, viewport)),
                scene.toy().and_then(|toy| self.toy.toy(&toy, viewport)),
                fonts.filter(|_| visible).and_then(|fonts| self.effect.effect(&input, fonts, viewport)),
            )
        });
        self.layers.clear();
        // 小键盘在角色下面（前爪压在键帽上），玩具与特效在上面。
        for (image, behind) in [(keyboard, true), (toy, false), (effect, false)] {
            if let Some(Painted { data, width, rect }) = image {
                self.layers.add(&self.renderer, Layer { data, width, rect, at, behind });
            }
        }
        self.renderer.draw_with(
            &drawing,
            &self.skin.as_ref().unwrap().1,
            &target.create_view(&Default::default()),
            View {
                scale: scale as f32,
                origin: [(-left / scale) as f32, (-below / scale) as f32],
                height: frame.size.1,
            },
            &self.layers,
        );
        Ok(())
    }

    pub fn present(
        &mut self,
        texture: wgpu::SurfaceTexture,
        frame: &Frame,
        scene: &Scene,
        scale: f64,
    ) -> Result<(), Box<dyn Error>> {
        perf::time(Phase::Draw, || self.draw(&texture.texture, frame, scene, scale))?;
        perf::time(Phase::Present, || self.queue.present(texture));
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
        perf::time(Phase::Draw, || self.draw(&off.texture, &off.frame, scene, scale))?;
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
    pub frame: Frame,
}

impl Offscreen {
    pub fn new(gpu: &Gpu, frame: Frame) -> Self {
        let (width, height) = frame.size;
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
        Self { texture, buffer, row, frame }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cat_core::Act;

    #[test]
    #[ignore = "需要可用的显卡或软件渲染驱动"]
    fn composites_every_skin_on_transparent_pixels() {
        let instance = device::instance();
        let (mut gpu, _) = Gpu::new(&instance, false).unwrap();
        for scale in [0.72, 1.08] {
            let frame = Frame::new(scale);
            let size = frame.size;
            let off = Offscreen::new(&gpu, frame);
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
                assert_eq!(gpu.fault(), None);
            }
        }
    }

    #[test]
    fn every_size_fits_around_the_same_feet() {
        for largest in [1.5, 1.875, 2.25, 3.0] {
            let room = Frame::new(largest);
            for n in 0..=100 {
                let scale = 0.3 + (largest - 0.3) * f64::from(n) / 100.;
                let (left, below) = room.margin(scale);
                let (w, h) = (f64::from(cat_core::CANVAS.0) * scale, f64::from(cat_core::CANVAS.1) * scale);
                assert!(left > -1e-6 && below > -1e-6, "{scale} / {largest}");
                assert!(left + w < f64::from(room.size.0) + 1e-6 && below + h < f64::from(room.size.1) + 1e-6);
            }
        }
    }

    /// 在大画面里画小角色，与画面刚好够大时相同：小键盘、玩具、特效和角色对得上，也没有画到外面。
    #[test]
    #[ignore = "需要可用的显卡或软件渲染驱动"]
    fn a_larger_frame_shows_the_same_picture() {
        let instance = device::instance();
        let (mut gpu, _) = Gpu::new(&instance, false).unwrap();
        let all = cat_core::builtins();
        for (id, scale) in [("midnight", 0.36), ("midnight", 0.72), ("fox", 1.13), ("corgi", 0.72), ("bear", 1.5)] {
            let c = all.iter().find(|c| c.id == id).unwrap();
            let mut scene = Scene::new(c, 1, &Default::default());
            scene.cat.state.play(Act::LeftPaw, true);
            scene.cat.state.t = 0.18;
            (scene.cat.state.toy_show, scene.cat.state.key_show) = (0.8, 1.);
            let part = Frame::new(scale);
            let tight = Offscreen::new(&gpu, part);
            // 边缘抗锯齿按 2 × 2 像素一组计算，错开偶数个像素才能逐像素比较；只容许个别像素有舍入误差
            let ((w, h), (x, y)) = (part.size, part.feet);
            let room = Offscreen::new(&gpu, Frame { size: (w + 200, h + 120), feet: (x + 94, y + 70) });
            let mut read = |off: &Offscreen| {
                let mut out = Vec::new();
                gpu.read(off, &scene, scale, |rows| rows.for_each(|r| out.extend_from_slice(r))).unwrap();
                out
            };
            let (a, whole) = (read(&tight), read(&room));
            let row = (w + 200) as usize * 4;
            let b: Vec<u8> = whole
                .chunks_exact(row)
                .skip(70)
                .take(h as usize)
                .flat_map(|r| &r[94 * 4..(94 + w as usize) * 4])
                .copied()
                .collect();
            let far = a.iter().zip(&b).filter(|(a, b)| a.abs_diff(**b) > 3).count();
            assert!(a.len() == b.len() && far <= 8, "{id} {scale}：{far} / {}", a.len());
            let seen = |p: &[u8]| p.chunks_exact(4).filter(|p| p[3] > 0).count();
            assert!(seen(&b) > 500 && seen(&b) == seen(&whole), "{id} {scale}：画到了外面");
        }
    }
}
