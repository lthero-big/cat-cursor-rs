use crate::{device, Layers, Renderer, Skin, View};
use cat_core::{Character, Drawing, Outfit, Puppet, State, Wardrobe, CANVAS};
use image::RgbaImage;

/// 不开窗口，直接画成图片。没有显卡时会用系统的软件渲染。
pub struct Offscreen {
    device: wgpu::Device,
    queue: wgpu::Queue,
    renderer: Renderer,
    fault: device::Fault,
    /// 使用的显卡或软件渲染器。
    pub adapter: String,
}

impl Offscreen {
    // 仅本次对照使用，使用基线版本的 fs。
    pub fn benchmark(old: bool) -> Result<Self, String> {
        let gpu = device::open(&device::instance(), None, false, wgpu::Features::TIMESTAMP_QUERY)?;
        let source = include_str!("cat.wgsl").split_once("@fragment fn fs").unwrap().0.to_owned()
            + r#"@fragment fn fs(@builtin(position) pos: vec4f) -> @location(0) vec4f {
    let c = shade(pos.xy); let e = fwidth(c.rgb);
    if max(e.x, max(e.y, e.z)) < 0.06 { return c; }
    return (shade(pos.xy + vec2f(-0.125, -0.375)) + shade(pos.xy + vec2f(0.375, -0.125))
        + shade(pos.xy + vec2f(-0.375, 0.125)) + shade(pos.xy + vec2f(0.125, 0.375))) * 0.25;
}
"#;
        let source = if old { &*source.leak() } else { include_str!("cat.wgsl") };
        let start = std::time::Instant::now();
        let mut renderer =
            Renderer::with_shader(&gpu.device, &gpu.queue, wgpu::TextureFormat::Rgba8Unorm, true, source);
        let elapsed = start.elapsed();
        use std::io::Write;
        writeln!(std::io::stdout(), "bench old={old} pipelines={elapsed:?} adapter={}", gpu.name).unwrap();
        renderer.measure();
        Ok(Offscreen { renderer, device: gpu.device, queue: gpu.queue, fault: gpu.fault, adapter: gpu.name })
    }

    pub fn new() -> Result<Self, String> {
        Self::open(true, false)
    }

    /// 只用系统自带的软件渲染，较慢，在显卡不能用时代替。
    pub fn software() -> Result<Self, String> {
        Self::open(true, true)
    }

    /// `cull` 为 `false` 时不走任何捷径，用来核对画面。见 [`Renderer::with_culling`]。
    pub fn with_culling(cull: bool) -> Result<Self, String> {
        Self::open(cull, false)
    }

    fn open(cull: bool, software: bool) -> Result<Self, String> {
        let gpu = device::open(&device::instance(), None, software, wgpu::Features::empty())?;
        let renderer = Renderer::with_culling(&gpu.device, &gpu.queue, wgpu::TextureFormat::Rgba8Unorm, cull);
        match gpu.fault.get() {
            Some(e) => Err(format!("显卡无法准备画面（{e}）")),
            None => {
                Ok(Offscreen { renderer, device: gpu.device, queue: gpu.queue, fault: gpu.fault, adapter: gpu.name })
            }
        }
    }

    /// 显卡出错的原因。有值时画不出图，要重新建一个。
    pub fn fault(&self) -> Option<String> {
        self.fault.get()
    }

    /// 主动丢掉设备，测试恢复用。
    pub fn lose(&self) {
        self.device.destroy();
        self.fault.set("测试：设备丢失");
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
        let image = self.read(drawing, skin, scale, layers);
        if let Err(e) = &image {
            self.fault.set(e);
        }
        // 出错时读到的内容不可信
        match self.fault() {
            Some(e) => Err(e),
            None => image,
        }
    }

    fn read(&self, drawing: &Drawing, skin: &Skin, scale: f32, layers: &Layers) -> Result<RgbaImage, String> {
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
