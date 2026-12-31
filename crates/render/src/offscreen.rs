use crate::{Layers, Renderer, Skin, View};
use cat_core::{Character, Drawing, Outfit, Puppet, State, Wardrobe, CANVAS};
use image::RgbaImage;

/// 不开窗口，直接画成图片。没有显卡时会用系统的软件渲染。
pub struct Offscreen {
    device: wgpu::Device,
    queue: wgpu::Queue,
    renderer: Renderer,
    /// 使用的显卡或软件渲染器。
    pub adapter: String,
}

impl Offscreen {
    pub fn new() -> Result<Self, String> {
        Self::with_culling(true)
    }

    /// `cull` 为 `false` 时不走任何捷径，用来核对画面。见 [`Renderer::with_culling`]。
    pub fn with_culling(cull: bool) -> Result<Self, String> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let adapter = pollster::block_on(instance.request_adapter(&Default::default()))
            .map_err(|e| format!("找不到可用的显卡或软件渲染器（{e}）"))?;
        let (device, queue) = pollster::block_on(adapter.request_device(&Default::default()))
            .map_err(|e| format!("显卡无法启动（{e}）"))?;
        let info = adapter.get_info();
        Ok(Offscreen {
            renderer: Renderer::with_culling(&device, &queue, wgpu::TextureFormat::Rgba8Unorm, cull),
            device,
            queue,
            adapter: format!("{}（{}）", info.name, info.backend),
        })
    }

    pub fn load(&self, c: &Character) -> Result<Skin, String> {
        self.renderer.load(c)
    }

    pub fn renderer(&self) -> &Renderer {
        &self.renderer
    }

    /// 画出角色在 `state` 时的静态图，透明背景，大小是整张画布乘以 `scale`。
    pub fn still(&self, c: &Character, skin: &Skin, state: &State, scale: f32) -> Result<RgbaImage, String> {
        let mut puppet = Puppet::new(c);
        puppet.snap(state);
        self.image(&puppet.draw(state), skin, scale)
    }

    /// 与 [`Offscreen::still`] 相同，但穿上指定的搭配。同时返回穿不上的服装和原因。
    pub fn dressed(
        &self,
        c: &Character,
        outfit: &Outfit,
        wardrobe: &Wardrobe,
        state: &State,
        scale: f32,
    ) -> Result<(RgbaImage, Vec<String>), String> {
        let mut puppet = Puppet::new(c);
        let problems = puppet.wear(outfit, wardrobe);
        puppet.snap(state);
        Ok((self.image(&puppet.draw(state), &self.load(c)?, scale)?, problems))
    }

    pub fn image(&self, drawing: &Drawing, skin: &Skin, scale: f32) -> Result<RgbaImage, String> {
        self.image_with(drawing, skin, scale, &Layers::default())
    }

    /// 角色上面再盖上小图。
    pub fn image_with(&self, drawing: &Drawing, skin: &Skin, scale: f32, layers: &Layers) -> Result<RgbaImage, String> {
        let [w, h] = [CANVAS.0, CANVAS.1].map(|x| (x * scale).round().max(1.0) as u32);
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("offscreen"),
            size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let view = View { scale, origin: [0.0; 2], height: h };
        self.renderer.draw_with(drawing, skin, &texture.create_view(&Default::default()), view, layers);

        let row = (w * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("readback"),
            size: (row * h) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = self.device.create_command_encoder(&Default::default());
        encoder.copy_texture_to_buffer(
            texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: None },
            },
            texture.size(),
        );
        self.queue.submit([encoder.finish()]);
        buffer.map_async(wgpu::MapMode::Read, .., |_| {});
        self.device.poll(wgpu::PollType::wait_indefinitely()).map_err(|e| format!("显卡没有响应（{e}）"))?;
        let data = buffer.get_mapped_range(..).map_err(|e| format!("读不回图片（{e}）"))?;
        let mut out = RgbaImage::new(w, h);
        for (from, to) in data.chunks(row as usize).zip(out.chunks_mut(w as usize * 4)) {
            to.copy_from_slice(&from[..to.len()]);
        }
        // PNG 要求颜色不预乘透明度
        for p in out.pixels_mut() {
            let a = p[3] as u32;
            if a > 0 {
                for c in &mut p.0[..3] {
                    *c = ((*c as u32 * 255 + a / 2) / a).min(255) as u8;
                }
            }
        }
        Ok(out)
    }
}
