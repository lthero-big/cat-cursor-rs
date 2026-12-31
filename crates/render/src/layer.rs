//! 和角色一起显示的小图：特效、玩具、小键盘等。
//!
//! 所有小图和角色在同一次绘制里提交，每张只上传有内容的区域。
use crate::Renderer;

/// 一张小图。`data` 是预乘透明度的 RGBA，从上到下，每行 `width` 个像素。
pub struct Layer<'a> {
    pub data: &'a [u8],
    pub width: u32,
    /// 只用这一块：左、上、宽、高。
    pub rect: [u32; 4],
    /// `data` 的左上角在画面上的位置，像素，y 向下。
    pub at: [i32; 2],
    /// 垫在角色下面，而不是盖在上面。
    pub behind: bool,
}

struct Slot {
    texture: wgpu::Texture,
    corner: wgpu::Buffer,
    group: wgpu::BindGroup,
    /// 在画面上的位置：左、上、宽、高。
    area: [i32; 4],
    behind: bool,
}

/// 一帧里的全部小图。盖在角色上面的，后加入的在上；垫在下面的，后加入的在下。贴图留着反复使用。
#[derive(Default)]
pub struct Layers {
    slots: Vec<Slot>,
    used: usize,
}

impl Layers {
    /// 开始新的一帧。
    pub fn clear(&mut self) {
        self.used = 0;
    }

    pub fn add(&mut self, renderer: &Renderer, layer: Layer) {
        let [x, y, w, h] = layer.rect;
        if w == 0 || h == 0 {
            return;
        }
        let old = self.slots.get(self.used).map(|s| s.texture.size());
        if old.is_none_or(|s| s.width < w || s.height < h) {
            // 取整并只增不减，大小来回变化时不用重建
            let (ow, oh) = old.map_or((0, 0), |s| (s.width, s.height));
            let slot = Slot::new(renderer, w.next_multiple_of(64).max(ow), h.next_multiple_of(64).max(oh));
            self.slots.truncate(self.used);
            self.slots.push(slot);
        }
        let slot = &mut self.slots[self.used];
        self.used += 1;
        slot.behind = layer.behind;
        slot.area = [layer.at[0] + x as i32, layer.at[1] + y as i32, w as i32, h as i32];
        let corner = [slot.area[0], slot.area[1], 0, 0];
        renderer.queue.write_buffer(&slot.corner, 0, bytemuck::cast_slice(&corner));
        renderer.queue.write_texture(
            slot.texture.as_image_copy(),
            layer.data,
            wgpu::TexelCopyBufferLayout {
                offset: u64::from(y * layer.width + x) * 4,
                bytes_per_row: Some(layer.width * 4),
                rows_per_image: None,
            },
            wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        );
        renderer.count(|c| c.uploaded += u64::from(w * h) * 4);
    }

    pub(crate) fn draw(&self, renderer: &Renderer, pass: &mut wgpu::RenderPass, target: wgpu::Extent3d) {
        for slot in &self.slots[..self.used] {
            let [x, y, w, h] = slot.area;
            let (right, bottom) = ((x + w).min(target.width as i32), (y + h).min(target.height as i32));
            let (x, y) = (x.max(0), y.max(0));
            if x >= right || y >= bottom {
                continue;
            }
            pass.set_pipeline(if slot.behind { &renderer.layer_behind } else { &renderer.layer });
            pass.set_bind_group(0, &slot.group, &[]);
            pass.set_scissor_rect(x as u32, y as u32, (right - x) as u32, (bottom - y) as u32);
            pass.draw(0..3, 0..1);
            renderer.count(|c| c.draws += 1);
        }
    }
}

/// 与 `layer.wgsl` 一致：小图，以及它的位置。
pub(crate) fn group_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    let entry =
        |binding, ty| wgpu::BindGroupLayoutEntry { binding, visibility: wgpu::ShaderStages::FRAGMENT, ty, count: None };
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("layer"),
        entries: &[
            entry(
                0,
                wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: false },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
            ),
            entry(
                1,
                wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
            ),
        ],
    })
}

impl Slot {
    fn new(renderer: &Renderer, width: u32, height: u32) -> Self {
        let texture = renderer.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("layer"),
            size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let corner = renderer.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("layer corner"),
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let group = renderer.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("layer"),
            layout: &renderer.layer_group,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&texture.create_view(&Default::default())),
                },
                wgpu::BindGroupEntry { binding: 1, resource: corner.as_entire_binding() },
            ],
        });
        renderer.count(|c| c.textures += 1);
        Self { texture, corner, group, area: [0; 4], behind: false }
    }
}
