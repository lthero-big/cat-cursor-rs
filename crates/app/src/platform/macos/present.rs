//! 通过 `wgpu` Metal 后端将角色、服装与特效直接绘制到透明 `CAMetalLayer`。
use super::desktop::WindowLayout;
use super::overlay::Overlay;
use super::Result;
use crate::render::{Gpu, FORMAT};
use crate::scene::Scene;
use cat_core::math::P2;

pub struct Presenter {
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    gpu: Gpu,
    layout: WindowLayout,
}

impl Presenter {
    pub fn new(overlay: &Overlay, layout: WindowLayout) -> Result<Self> {
        let instance = cat_render::device::instance();
        // 安全性：`Overlay` 持有 `CAMetalLayer` 且生命周期长于 `Presenter`，
        // `wgpu-hal` Metal 表面也会自行 retain 该 layer。
        let surface = unsafe {
            instance.create_surface_unsafe(wgpu::SurfaceTargetUnsafe::CoreAnimationLayer(overlay.layer_ptr()))
        }?;
        let (gpu, adapter) = Gpu::new(&instance, false)?;
        if !adapter.is_surface_supported(&surface) {
            return Err("当前 Metal 显卡不支持该透明悬浮窗".into());
        }
        let can = surface.get_capabilities(&adapter);
        if !can.formats.contains(&FORMAT) || !can.alpha_modes.contains(&wgpu::CompositeAlphaMode::PreMultiplied) {
            return Err("当前 Metal 表面不支持预乘透明 BGRA8 绘制".into());
        }
        let mut config = surface
            .get_default_config(&adapter, layout.frame.size.0, layout.frame.size.1)
            .ok_or("无法生成 Metal 表面配置")?;
        config.format = FORMAT;
        config.alpha_mode = wgpu::CompositeAlphaMode::PreMultiplied;
        config.present_mode = wgpu::PresentMode::Fifo;
        config.desired_maximum_frame_latency = 1;
        overlay.set_backing_scale(layout.backing);
        surface.configure(&gpu.device, &config);
        Ok(Self { surface, config, gpu, layout })
    }

    pub fn gpu_name(&self) -> &str {
        &self.gpu.name
    }

    /// 渲染并提交一帧。`feet_pt` 为 Cocoa 全局点坐标，`render_scale_px` 为物理像素倍率。
    pub fn show(
        &mut self,
        overlay: &Overlay,
        feet_pt: P2,
        layout: WindowLayout,
        scene: &Scene,
        render_scale_px: f64,
    ) -> Result<()> {
        overlay.set_backing_scale(layout.backing);
        overlay.place(layout.origin_for_feet(feet_pt), layout.size_pt);
        if self.layout.frame != layout.frame {
            self.layout = layout;
            (self.config.width, self.config.height) = layout.frame.size;
            self.surface.configure(&self.gpu.device, &self.config);
        } else {
            self.layout = layout;
        }
        match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(next) | wgpu::CurrentSurfaceTexture::Suboptimal(next) => {
                self.gpu.present(next, &self.layout.frame, scene, render_scale_px)?;
            }
            wgpu::CurrentSurfaceTexture::Timeout | wgpu::CurrentSurfaceTexture::Occluded => {}
            wgpu::CurrentSurfaceTexture::Outdated => self.surface.configure(&self.gpu.device, &self.config),
            wgpu::CurrentSurfaceTexture::Lost => return Err("Metal 窗口画面已丢失".into()),
            wgpu::CurrentSurfaceTexture::Validation => return Err("Metal 窗口画面无效".into()),
        }
        if let Some(error) = self.gpu.fault() {
            return Err(format!("Metal 设备出错（{error}）").into());
        }
        Ok(())
    }
}
