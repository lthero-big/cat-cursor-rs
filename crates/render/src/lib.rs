//! 用 `wgpu` 画角色。窗口由调用方负责，这里只往给定的贴图上画。
//!
//! 输出是预乘透明度，目标贴图要用非 sRGB 格式（例如 `Bgra8Unorm`），颜色才与上游一致。

mod offscreen;
mod sticker;
mod timer;

pub use offscreen::Offscreen;

use cat_core::{
    quadruped::{Prim, RigFrame, Uniforms, MAX_PRIMS},
    Character, Drawing, Look, PictureFrame,
};
use wgpu::util::{DeviceExt, TextureDataOrder};

/// 画布的哪一部分画到贴图上。
#[derive(Clone, Copy, Debug)]
pub struct View {
    /// 每个画布单位占多少像素。
    pub scale: f32,
    /// 贴图左下角对应的画布位置。
    pub origin: [f32; 2],
    /// 贴图高度，像素。
    pub height: u32,
}

/// 某个角色画之前要准备好的东西。换角色时重新 [`Renderer::load`]。
pub struct Skin(Option<wgpu::BindGroup>);

pub struct Renderer {
    device: wgpu::Device,
    queue: wgpu::Queue,
    rig: wgpu::RenderPipeline,
    rig_uniforms: wgpu::Buffer,
    rig_prims: wgpu::Buffer,
    rig_group: wgpu::BindGroup,
    picture: wgpu::RenderPipeline,
    picture_uniforms: wgpu::Buffer,
    picture_group: wgpu::BindGroup,
    sampler: wgpu::Sampler,
    timer: Option<timer::Timer>,
}

const PICTURE_UNIFORMS: u64 = 64;

impl Renderer {
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        let pipeline = |label, source| {
            let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some(label), source });
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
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
                    targets: &[Some(format.into())],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let buffer = |label, size| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        let group = |pipeline: &wgpu::RenderPipeline, buffers: &[&wgpu::Buffer]| {
            let entries: Vec<_> = (0..)
                .zip(buffers)
                .map(|(binding, b)| wgpu::BindGroupEntry { binding, resource: b.as_entire_binding() })
                .collect();
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout: &pipeline.get_bind_group_layout(0),
                entries: &entries,
            })
        };
        let rig = pipeline("cat", wgpu::ShaderSource::Wgsl(include_str!("cat.wgsl").into()));
        let picture = pipeline("picture", wgpu::ShaderSource::Wgsl(include_str!("picture.wgsl").into()));
        let rig_uniforms = buffer("cat uniforms", size_of::<Uniforms>() as u64);
        let rig_prims = buffer("cat bones", (size_of::<Prim>() * MAX_PRIMS) as u64);
        let picture_uniforms = buffer("picture uniforms", PICTURE_UNIFORMS);
        Renderer {
            rig_group: group(&rig, &[&rig_uniforms, &rig_prims]),
            picture_group: group(&picture, &[&picture_uniforms]),
            sampler: device.create_sampler(&wgpu::SamplerDescriptor {
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                mipmap_filter: wgpu::MipmapFilterMode::Linear,
                ..Default::default()
            }),
            device: device.clone(),
            queue: queue.clone(),
            rig,
            rig_uniforms,
            rig_prims,
            picture,
            picture_uniforms,
            timer: None,
        }
    }

    /// 开始测量显卡耗时。设备要启用 `TIMESTAMP_QUERY`，否则什么也不做。
    pub fn measure(&mut self) {
        self.timer = timer::Timer::new(&self.device, &self.queue);
    }

    /// 取走新得到的显卡耗时，毫秒。结果会晚几帧。
    pub fn timings(&self) -> Vec<f32> {
        self.timer.as_ref().map_or(Vec::new(), |t| t.take(&self.device))
    }

    /// 准备一个角色。图片角色的图片打不开时返回原因。
    pub fn load(&self, c: &Character) -> Result<Skin, String> {
        let Look::Picture(spec) = &c.look else { return Ok(Skin(None)) };
        let mut level = sticker::make(spec)?;
        // 角色常画得比原图小，逐级缩小后再取样才不会有锯齿
        let (mut data, mut levels) = (level.as_raw().clone(), 1);
        while level.width() > 16 {
            level = halve(&level);
            data.extend_from_slice(level.as_raw());
            levels += 1;
        }
        let texture = self.device.create_texture_with_data(
            &self.queue,
            &wgpu::TextureDescriptor {
                label: Some("sticker"),
                size: wgpu::Extent3d { width: sticker::SIZE, height: sticker::SIZE, depth_or_array_layers: 1 },
                mip_level_count: levels,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
                texture_binding_view_dimension: None,
            },
            TextureDataOrder::LayerMajor,
            &data,
        );
        let view = texture.create_view(&Default::default());
        Ok(Skin(Some(self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("sticker"),
            layout: &self.picture.get_bind_group_layout(1),
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&view) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.sampler) },
            ],
        }))))
    }

    /// 清空 `target` 并画上一帧。`skin` 要来自同一个角色。
    pub fn draw(&self, drawing: &Drawing, skin: &Skin, target: &wgpu::TextureView, view: View) {
        match drawing {
            Drawing::Rig(f) => {
                self.write_rig(f, view);
                self.pass(target, &self.rig, &[&self.rig_group]);
            }
            Drawing::Picture(f) => {
                self.write_picture(f, view);
                let art = skin.0.as_ref().expect("图片角色要用自己的 Skin");
                self.pass(target, &self.picture, &[&self.picture_group, art]);
            }
        }
    }

    fn pass(&self, target: &wgpu::TextureView, pipeline: &wgpu::RenderPipeline, groups: &[&wgpu::BindGroup]) {
        let mut encoder = self.device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                timestamp_writes: self.timer.as_ref().and_then(timer::Timer::writes),
                ..Default::default()
            });
            pass.set_pipeline(pipeline);
            for (i, g) in (0..).zip(groups) {
                pass.set_bind_group(i, *g, &[]);
            }
            pass.draw(0..3, 0..1);
        }
        match &self.timer {
            Some(timer) => timer.submit(&self.queue, encoder),
            None => drop(self.queue.submit([encoder.finish()])),
        }
    }

    fn write_rig(&self, f: &RigFrame, v: View) {
        let [ox, oy] = v.origin;
        let mut u = f.uniforms;
        let prims: Vec<Prim> = f.prims[..f.prims.len().min(MAX_PRIMS)]
            .iter()
            .map(|p| {
                let mut p = *p;
                for q in [&mut p.a, &mut p.b] {
                    q[0] -= ox;
                    q[1] -= oy;
                }
                for i in 0..4 {
                    p.sh[i] -= v.origin[i % 2];
                }
                p
            })
            .collect();
        u.view = [v.scale, v.height as f32, prims.len() as f32, u.view[3]];
        u.head_c[0] -= ox;
        u.head_c[1] -= oy;
        self.queue.write_buffer(&self.rig_uniforms, 0, bytemuck::bytes_of(&u));
        self.queue.write_buffer(&self.rig_prims, 0, bytemuck::cast_slice(&prims));
    }

    fn write_picture(&self, f: &PictureFrame, v: View) {
        let [ox, oy] = v.origin;
        let (sin, cos) = f.rotation.sin_cos();
        let level = (sticker::SIZE as f32 / (f.side * v.scale)).log2().max(0.0);
        let u: [[f32; 4]; 4] = [
            [v.scale, v.height as f32, level, 0.0],
            [f.at[0] - ox, f.at[1] - oy, cos, sin],
            [f.side * f.scale[0], f.side * f.scale[1], f.foot, f.shadow_alpha],
            [f.shadow[0] - ox, f.shadow[1] - oy, f.shadow[2], f.shadow[3]],
        ];
        self.queue.write_buffer(&self.picture_uniforms, 0, bytemuck::bytes_of(&u));
    }
}

/// 缩小一半，每四个像素取平均。
fn halve(i: &image::RgbaImage) -> image::RgbaImage {
    image::RgbaImage::from_fn(i.width() / 2, i.height() / 2, |x, y| {
        let four = [(0, 0), (1, 0), (0, 1), (1, 1)].map(|(a, b)| i.get_pixel(x * 2 + a, y * 2 + b).0);
        image::Rgba(std::array::from_fn(|c| (four.iter().map(|p| p[c] as u32).sum::<u32>() / 4) as u8))
    })
}
