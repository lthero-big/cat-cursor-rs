//! 把画面放到透明窗口上的两种方式。
use super::window::Overlay;
use super::Result;
use crate::options::Display;
use crate::perf::{self, Phase};
use crate::render::{canvas_size, Gpu, Offscreen, FORMAT};
use crate::scene::Scene;
use raw_window_handle::{RawDisplayHandle, RawWindowHandle, Win32WindowHandle, WindowsDisplayHandle};
use std::ffi::c_void;
use std::num::NonZeroIsize;
use windows::Win32::Foundation::{COLORREF, POINT, SIZE};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GdiFlush, SelectObject, AC_SRC_ALPHA, AC_SRC_OVER,
    BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION, DIB_RGB_COLORS, HBITMAP, HDC, HGDIOBJ,
};
use windows::Win32::UI::WindowsAndMessaging::{UpdateLayeredWindow, ULW_ALPHA};

pub enum Presenter {
    /// 显卡直接显示：DirectComposition 交换链，预乘透明度。
    Direct { surface: wgpu::Surface<'static>, config: wgpu::SurfaceConfiguration, gpu: Gpu, at: Option<POINT> },
    /// 上游的做法：读回像素，再用 UpdateLayeredWindow 同时更新位置和画面。
    Layered { picture: Picture, off: Offscreen, gpu: Gpu },
}

impl Presenter {
    pub fn new(display: Display, overlay: &Overlay, size: (u32, u32)) -> Result<Self> {
        let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
        descriptor.backends = wgpu::Backends::DX12;
        descriptor.backend_options.dx12.presentation_system = wgpu::Dx12SwapchainKind::DxgiFromVisual;
        let instance = wgpu::Instance::new(descriptor);
        if display == Display::Layered {
            let (gpu, _) = Gpu::new(&instance, None)?;
            return Ok(Self::Layered { picture: Picture::new(size)?, off: Offscreen::new(&gpu, size), gpu });
        }

        let hwnd = NonZeroIsize::new(overlay.hwnd.0 as isize).ok_or("窗口无效")?;
        // 安全性：窗口由调用者持有，且在 Presenter 之后才销毁。
        let surface = unsafe {
            instance.create_surface_unsafe(wgpu::SurfaceTargetUnsafe::RawHandle {
                raw_display_handle: Some(RawDisplayHandle::Windows(WindowsDisplayHandle::new())),
                raw_window_handle: RawWindowHandle::Win32(Win32WindowHandle::new(hwnd)),
            })
        }?;
        let (gpu, adapter) = Gpu::new(&instance, Some(&surface))?;
        let can = surface.get_capabilities(&adapter);
        if !can.alpha_modes.contains(&wgpu::CompositeAlphaMode::PreMultiplied) || !can.formats.contains(&FORMAT) {
            return Err("这台电脑不支持 wgpu 透明窗口，请改用 --display layered 启动".into());
        }
        let mut config = surface.get_default_config(&adapter, size.0, size.1).ok_or("显卡不支持这个窗口")?;
        config.format = FORMAT;
        config.alpha_mode = wgpu::CompositeAlphaMode::PreMultiplied;
        // 主循环已经和合成器同步，这里不再排队，以减少延迟。
        config.present_mode = wgpu::PresentMode::Mailbox;
        config.desired_maximum_frame_latency = 1;
        overlay.place(POINT::default(), size)?;
        surface.configure(&gpu.device, &config);
        Ok(Self::Direct { surface, config, gpu, at: None })
    }

    pub fn gpu_name(&self) -> &str {
        match self {
            Self::Direct { gpu, .. } | Self::Layered { gpu, .. } => &gpu.name,
        }
    }

    pub fn timings(&self) -> Vec<f32> {
        match self {
            Self::Direct { gpu, .. } | Self::Layered { gpu, .. } => gpu.timings(),
        }
    }

    /// 把窗口放到 `to`，并显示一帧。
    pub fn show(&mut self, overlay: &Overlay, to: POINT, scene: &Scene, scale: f64) -> Result<()> {
        let size = canvas_size(scale);
        match self {
            Self::Direct { surface, config, gpu, at } => {
                let resized = (config.width, config.height) != size;
                if resized || *at != Some(to) {
                    overlay.place(to, size)?;
                    *at = Some(to);
                }
                if resized {
                    (config.width, config.height) = size;
                    surface.configure(&gpu.device, config);
                }
                match perf::time(Phase::Acquire, || surface.get_current_texture()) {
                    wgpu::CurrentSurfaceTexture::Success(frame) | wgpu::CurrentSurfaceTexture::Suboptimal(frame) => {
                        gpu.present(frame, scene, scale)?;
                    }
                    // 跳过这一帧，下一帧再试。
                    wgpu::CurrentSurfaceTexture::Timeout | wgpu::CurrentSurfaceTexture::Occluded => {}
                    wgpu::CurrentSurfaceTexture::Outdated => surface.configure(&gpu.device, config),
                    wgpu::CurrentSurfaceTexture::Lost => return Err("窗口画面已丢失".into()),
                    wgpu::CurrentSurfaceTexture::Validation => return Err("窗口画面无效".into()),
                }
            }
            Self::Layered { picture, off, gpu } => {
                if picture.size != size {
                    *picture = Picture::new(size)?;
                    *off = Offscreen::new(gpu, size);
                }
                gpu.read(off, scene, scale, |rows| picture.fill(rows))?;
                perf::time(Phase::Present, || picture.put_alpha(overlay, to, scene.alpha))?;
            }
        }
        let (Self::Direct { gpu, .. } | Self::Layered { gpu, .. }) = self;
        if gpu.failed() {
            return Err("显卡设备已丢失或出错".into());
        }
        Ok(())
    }
}

/// 内存中的一张图片，供 UpdateLayeredWindow 使用。BGRA，预乘透明度，从上到下。
pub struct Picture {
    pub(super) size: (u32, u32),
    dc: HDC,
    bitmap: HBITMAP,
    previous: HGDIOBJ,
    bits: *mut u8,
}

impl Picture {
    pub(super) fn new(size: (u32, u32)) -> Result<Self> {
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: size.0 as i32,
                biHeight: -(size.1 as i32), // 负数表示从上到下
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut c_void = std::ptr::null_mut();
        unsafe {
            let dc = CreateCompatibleDC(None);
            let bitmap = match CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0) {
                Ok(bitmap) => bitmap,
                Err(e) => {
                    let _ = DeleteDC(dc);
                    return Err(e.into());
                }
            };
            let previous = SelectObject(dc, bitmap.into());
            Ok(Self { size, dc, bitmap, previous, bits: bits.cast() })
        }
    }

    pub(super) fn fill(&mut self, rows: &mut dyn Iterator<Item = &[u8]>) {
        let (width, height) = (self.size.0 as usize * 4, self.size.1 as usize);
        // 安全性：CreateDIBSection 分配了 宽 × 高 × 4 字节，且只有这里访问；先等 GDI 用完。
        let pixels = unsafe {
            let _ = GdiFlush();
            std::slice::from_raw_parts_mut(self.bits, width * height)
        };
        for (to, from) in pixels.chunks_exact_mut(width).zip(rows) {
            to.copy_from_slice(from);
        }
    }

    pub(super) fn put(&self, overlay: &Overlay, to: POINT) -> Result<()> {
        self.put_alpha(overlay, to, 255)
    }
    fn put_alpha(&self, overlay: &Overlay, to: POINT, alpha: u8) -> Result<()> {
        let size = SIZE { cx: self.size.0 as i32, cy: self.size.1 as i32 };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: alpha,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        let from = POINT::default();
        Ok(unsafe {
            UpdateLayeredWindow(
                overlay.hwnd,
                None,
                Some(&to),
                Some(&size),
                Some(self.dc),
                Some(&from),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            )
        }?)
    }
}

impl Drop for Picture {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.previous);
            let _ = DeleteObject(self.bitmap.into());
            let _ = DeleteDC(self.dc);
        }
    }
}
