//! 用 `wgpu` 画角色。窗口由调用方负责，这里只往给定的贴图上画。
//!
//! 输出是预乘透明度，目标贴图要用非 sRGB 格式（例如 `Bgra8Unorm`），颜色才与上游一致。

mod clip;
pub mod device;
mod layer;
mod offscreen;
mod sticker;
mod timer;

pub use layer::{Layer, Layers};
pub use offscreen::Offscreen;

use cat_core::{
    quadruped::{Prim, RigFrame, Uniforms, MAX_PRIMS},
    Character, Drawing, Look, PictureFrame,
};
use std::cell::Cell;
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

/// 从上次读取以来做了多少事。与电脑快慢无关，用来防止以后变慢。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    pub submits: u32,
    pub draws: u32,
    /// 为小图新建贴图的次数。
    pub textures: u32,
    /// 上传的小图像素，字节。
    pub uploaded: u64,
    /// 逐像素计算角色的面积，像素。
    pub shaded: u64,
}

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
    layer: wgpu::RenderPipeline,
    layer_behind: wgpu::RenderPipeline,
    layer_group: wgpu::BindGroupLayout,
    cull: bool,
    counts: Cell<Counts>,
}

const PICTURE_UNIFORMS: u64 = 64;

impl Renderer {
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        Self::with_culling(device, queue, format, true)
    }

    /// `cull` 为 `false` 时每个像素都计算全部骨头，慢得多，只用来核对画面。
    pub fn with_culling(device: &wgpu::Device, queue: &wgpu::Queue, format: wgpu::TextureFormat, cull: bool) -> Self {
        let pipeline_with = |label, source, blend, constants: &[(&str, f64)], layout: Option<&wgpu::PipelineLayout>| {
            let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some(label), source });
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout,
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
                    compilation_options: wgpu::PipelineCompilationOptions { constants, ..Default::default() },
                    targets: &[Some(wgpu::ColorTargetState { format, blend, write_mask: Default::default() })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let pipeline = |label, source, blend, constants| pipeline_with(label, source, blend, constants, None);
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
        let wgsl = |text: &'static str| wgpu::ShaderSource::Wgsl(text.into());
        let constants = [("CULL", f64::from(u8::from(cull)))];
        let over = Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING);
        // 桌面端保持原有无混合管线；网页端需在同一画布上叠画舞台角色与光标宠物，仅对 wasm32 启用预乘混合。
        let rig_blend = if cfg!(target_arch = "wasm32") { over } else { None };
        let rig = pipeline("cat", wgsl(include_str!("cat.wgsl")), rig_blend, &constants);
        let picture = pipeline("picture", wgsl(include_str!("picture.wgsl")), rig_blend, &[]);
        // 垫在已经画好的角色下面，与先画小图再画角色的效果相同。
        let under = wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::OneMinusDstAlpha,
            dst_factor: wgpu::BlendFactor::One,
            operation: wgpu::BlendOperation::Add,
        };
        let under = Some(wgpu::BlendState { color: under, alpha: under });
        // 上下两种小图共用贴图，所以要共用同一个布局。
        let layer_group = layer::group_layout(device);
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("layer"),
            bind_group_layouts: &[Some(&layer_group)],
            immediate_size: 0,
        });
        let layer = pipeline_with("layer", wgsl(include_str!("layer.wgsl")), over, &[], Some(&layout));
        let layer_behind = pipeline_with("layer behind", wgsl(include_str!("layer.wgsl")), under, &[], Some(&layout));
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
            layer,
            layer_behind,
            layer_group,
            cull,
            counts: Cell::default(),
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

    /// 取走从上次以来的计数。
    pub fn counts(&self) -> Counts {
        self.counts.take()
    }

    fn count(&self, add: impl FnOnce(&mut Counts)) {
        let mut counts = self.counts.get();
        add(&mut counts);
        self.counts.set(counts);
    }

    /// 清空 `target` 并画上一帧。`skin` 要来自同一个角色。
    pub fn draw(&self, drawing: &Drawing, skin: &Skin, target: &wgpu::TextureView, view: View) {
        self.draw_with(drawing, skin, target, view, &Layers::default());
    }

    /// 网页端：清空 `target` 并画出角色，同时将裁剪框顶部限制在 `clip_top` 像素以下（避免滚出视口时盖住顶栏）。
    #[cfg(target_arch = "wasm32")]
    pub fn draw_clipped(
        &self,
        drawing: &Drawing,
        skin: &Skin,
        target: &wgpu::TextureView,
        view: View,
        clip_top: u32,
    ) {
        self.draw_mode(drawing, skin, target, view, &Layers::default(), true, clip_top);
    }

    /// 网页端：保留 `target` 已有画面，把角色按预乘透明度叠画在上面。用于同一绘图上下文中画多个角色。
    #[cfg(target_arch = "wasm32")]
    pub fn draw_over(&self, drawing: &Drawing, skin: &Skin, target: &wgpu::TextureView, view: View) {
        self.draw_mode(drawing, skin, target, view, &Layers::default(), false, 0);
    }

    /// 网页端：清空 `target` 为全透明。
    #[cfg(target_arch = "wasm32")]
    pub fn clear(&self, target: &wgpu::TextureView) {
        let mut encoder = self.device.create_command_encoder(&Default::default());
        {
            let _pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
        }
        self.queue.submit([encoder.finish()]);
    }

    /// 与 [`Renderer::draw`] 相同，并在同一次提交里画上 `layers`。
    pub fn draw_with(&self, drawing: &Drawing, skin: &Skin, target: &wgpu::TextureView, view: View, layers: &Layers) {
        self.draw_mode(drawing, skin, target, view, layers, true, 0);
    }

    fn draw_mode(
        &self,
        drawing: &Drawing,
        skin: &Skin,
        target: &wgpu::TextureView,
        view: View,
        layers: &Layers,
        clear: bool,
        clip_top: u32,
    ) {
        let size = target.texture().size();
        let apply_clip = |mut area: [u32; 4]| {
            if clip_top > area[1] {
                let cut = (clip_top - area[1]).min(area[3]);
                area[1] += cut;
                area[3] -= cut;
            }
            area
        };
        match drawing {
            Drawing::Rig(f) => {
                self.write_rig(f, view);
                let area = if self.cull { clip::bounds(f, view, size) } else { [0, 0, size.width, size.height] };
                self.pass(target, &self.rig, &[&self.rig_group], apply_clip(area), layers, clear);
            }
            Drawing::Picture(f) => {
                self.write_picture(f, view);
                let art = skin.0.as_ref().expect("图片角色要用自己的 Skin");
                let area =
                    if self.cull { clip::picture_bounds(f, view, size) } else { [0, 0, size.width, size.height] };
                self.pass(target, &self.picture, &[&self.picture_group, art], apply_clip(area), layers, clear);
            }
        }
    }

    /// `area` 是角色所在的范围：左、上、宽、高。范围外保持透明。
    fn pass(
        &self,
        target: &wgpu::TextureView,
        pipeline: &wgpu::RenderPipeline,
        groups: &[&wgpu::BindGroup],
        area: [u32; 4],
        layers: &Layers,
        clear: bool,
    ) {
        let mut encoder = self.device.create_command_encoder(&Default::default());
        {
            let load = if clear { wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT) } else { wgpu::LoadOp::Load };
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load, store: wgpu::StoreOp::Store },
                })],
                timestamp_writes: self.timer.as_ref().and_then(timer::Timer::writes),
                ..Default::default()
            });
            pass.set_pipeline(pipeline);
            for (i, g) in (0..).zip(groups) {
                pass.set_bind_group(i, *g, &[]);
            }
            let [x, y, w, h] = area;
            if w > 0 && h > 0 {
                pass.set_scissor_rect(x, y, w, h);
                pass.draw(0..3, 0..1);
            }
            let target_size = target.texture().size();
            layers.draw(self, &mut pass, target_size);
            // WebGL2 的 present 通过 blitFramebuffer 复制到画布，且受当前裁剪框影响；
            // 仅在 wasm32 上于通道结束前还原全画布裁剪框，不影响桌面端命令流。
            #[cfg(target_arch = "wasm32")]
            pass.set_scissor_rect(0, 0, target_size.width, target_size.height);
        }
        self.count(|c| {
            c.submits += 1;
            c.draws += 1;
            c.shaded += u64::from(area[2]) * u64::from(area[3]);
        });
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
                p.color[3] = clip::reach(&p);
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

/// 网页端精简渲染器：只编译四足角色的 `cat.wgsl` 一条管线，跳过网页端未使用的贴纸与小图着色器，
/// 同时让 LTO 在 wasm32 产物中裁掉图片解码依赖，减少下载体积与着色器编译耗时。
#[cfg(target_arch = "wasm32")]
pub struct WebRigRenderer {
    device: wgpu::Device,
    queue: wgpu::Queue,
    rig: wgpu::RenderPipeline,
    rig_uniforms: wgpu::Buffer,
    rig_prims: wgpu::Buffer,
    rig_group: wgpu::BindGroup,
    counts: Cell<Counts>,
}

#[cfg(target_arch = "wasm32")]
impl WebRigRenderer {
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("cat"),
            source: wgpu::ShaderSource::Wgsl(include_str!("cat.wgsl").into()),
        });
        let constants = [("CULL", 1.0)];
        let rig = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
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
                compilation_options: wgpu::PipelineCompilationOptions { constants: &constants, ..Default::default() },
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: Default::default(),
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        let buffer = |label, size| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        let rig_uniforms = buffer("cat uniforms", size_of::<Uniforms>() as u64);
        let rig_prims = buffer("cat bones", (size_of::<Prim>() * MAX_PRIMS) as u64);
        let rig_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &rig.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: rig_uniforms.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: rig_prims.as_entire_binding() },
            ],
        });
        Self {
            device: device.clone(),
            queue: queue.clone(),
            rig,
            rig_uniforms,
            rig_prims,
            rig_group,
            counts: Cell::default(),
        }
    }

    pub fn counts(&self) -> Counts {
        self.counts.take()
    }

    pub fn draw_clipped(&self, frame: &RigFrame, target: &wgpu::TextureView, view: View, clip_top: u32) {
        self.draw_inner(frame, target, view, true, clip_top);
    }

    pub fn draw_over(&self, frame: &RigFrame, target: &wgpu::TextureView, view: View) {
        self.draw_inner(frame, target, view, false, 0);
    }

    pub fn clear(&self, target: &wgpu::TextureView) {
        let mut encoder = self.device.create_command_encoder(&Default::default());
        {
            let _pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
        }
        self.queue.submit([encoder.finish()]);
    }

    fn draw_inner(&self, f: &RigFrame, target: &wgpu::TextureView, v: View, clear: bool, clip_top: u32) {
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
                p.color[3] = clip::reach(&p);
                p
            })
            .collect();
        u.view = [v.scale, v.height as f32, prims.len() as f32, u.view[3]];
        u.head_c[0] -= ox;
        u.head_c[1] -= oy;
        self.queue.write_buffer(&self.rig_uniforms, 0, bytemuck::bytes_of(&u));
        self.queue.write_buffer(&self.rig_prims, 0, bytemuck::cast_slice(&prims));

        let size = target.texture().size();
        let mut area = clip::bounds(f, v, size);
        if clip_top > area[1] {
            let cut = (clip_top - area[1]).min(area[3]);
            area[1] += cut;
            area[3] -= cut;
        }
        let mut encoder = self.device.create_command_encoder(&Default::default());
        {
            let load = if clear { wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT) } else { wgpu::LoadOp::Load };
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load, store: wgpu::StoreOp::Store },
                })],
                ..Default::default()
            });
            pass.set_pipeline(&self.rig);
            pass.set_bind_group(0, &self.rig_group, &[]);
            let [x, y, w, h] = area;
            if w > 0 && h > 0 {
                pass.set_scissor_rect(x, y, w, h);
                pass.draw(0..3, 0..1);
            }
            // WebGL2 present 的 blitFramebuffer 受当前裁剪框影响，结束前还原为全画布。
            pass.set_scissor_rect(0, 0, size.width, size.height);
        }
        let mut c = self.counts.get();
        c.submits += 1;
        c.draws += 1;
        c.shaded += u64::from(area[2]) * u64::from(area[3]);
        self.counts.set(c);
        self.queue.submit([encoder.finish()]);
    }
}
