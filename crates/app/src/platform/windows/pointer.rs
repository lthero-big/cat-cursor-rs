//! 把系统箭头换成圆点。圆点由系统绘制，没有延迟，中心就是真实点击位置。
//! 文本、手型、缩放等指针有各自的含义，保持原样。
use std::sync::atomic::{AtomicBool, Ordering};
use windows::core::Result;
use windows::Win32::Graphics::Gdi::{CreateBitmap, DeleteObject};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateIconIndirect, DestroyCursor, GetSystemMetrics, SetSystemCursor, SystemParametersInfoW, HCURSOR, ICONINFO,
    OCR_APPSTARTING, OCR_NORMAL, SM_CXCURSOR, SPI_SETCURSORS, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
};

static REPLACED: AtomicBool = AtomicBool::new(false);

/// 替换箭头和“后台忙”两种指针。
pub fn replace(scale: f64, visible: bool) -> Result<()> {
    for id in [OCR_NORMAL, OCR_APPSTARTING] {
        let cursor = make_dot(scale, visible)?;
        REPLACED.store(true, Ordering::SeqCst);
        // 成功后光标归系统所有，失败时才由我们释放。
        if let Err(e) = unsafe { SetSystemCursor(cursor, id) } {
            let _ = unsafe { DestroyCursor(cursor) };
            return Err(e);
        }
    }
    Ok(())
}

/// 如果替换过，就恢复。
pub fn restore() {
    restore_pending(&REPLACED, reload);
}

fn restore_pending(pending: &AtomicBool, reset: impl FnOnce() -> Result<()>) {
    if pending.swap(false, Ordering::SeqCst) && reset().is_err() {
        pending.store(true, Ordering::SeqCst);
    }
}

/// 当前是否处于替换系统指针状态（例如隐藏箭头或圆点）。
pub fn is_replaced() -> bool {
    REPLACED.load(Ordering::SeqCst)
}

/// 让系统重新加载用户自己的整套指针。
pub fn reload() -> Result<()> {
    unsafe { SystemParametersInfoW(SPI_SETCURSORS, 0, None, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)) }
}

pub struct RestoreOnDrop;
impl Drop for RestoreOnDrop {
    fn drop(&mut self) {
        restore();
    }
}

fn make_dot(scale: f64, visible: bool) -> Result<HCURSOR> {
    let system = unsafe { GetSystemMetrics(SM_CXCURSOR) };
    let size = system.max(32).max((RADIUS * scale * 2.0).ceil() as i32 + 4);
    let mut pixels = dot_pixels(size as usize, scale);
    if !visible {
        pixels.fill(0);
    }
    // 单色掩码每行按 2 字节对齐，全 1 表示透明；实际透明度来自彩色位图。
    let mask = vec![0xFFu8; (size as usize).div_ceil(16) * 2 * size as usize];
    unsafe {
        let info = ICONINFO {
            fIcon: false.into(),
            xHotspot: size as u32 / 2,
            yHotspot: size as u32 / 2,
            hbmMask: CreateBitmap(size, size, 1, 1, Some(mask.as_ptr().cast())),
            hbmColor: CreateBitmap(size, size, 1, 32, Some(pixels.as_ptr().cast())),
        };
        let icon = CreateIconIndirect(&info);
        let _ = DeleteObject(info.hbmMask.into());
        let _ = DeleteObject(info.hbmColor.into());
        icon.map(|i| HCURSOR(i.0))
    }
}

/// 圆点半径和白边宽度（100% 缩放下的像素）。
const RADIUS: f64 = 4.5;
const RIM: f64 = 1.5;

/// BGRA，预乘透明度。白边深灰芯，深色和浅色背景上都看得清。
fn dot_pixels(size: usize, scale: f64) -> Vec<u8> {
    let center = (size / 2) as f64;
    let mut out = Vec::with_capacity(size * size * 4);
    for y in 0..size {
        for x in 0..size {
            let d = (x as f64 + 0.5 - center).hypot(y as f64 + 0.5 - center);
            let cover = |r: f64| (r - d + 0.5).clamp(0.0, 1.0);
            let (all, core) = (cover(RADIUS * scale), cover((RADIUS - RIM) * scale));
            let shade = (255.0 * all - (255.0 - 64.0) * core).round() as u8;
            out.extend([shade, shade, shade, (255.0 * all).round() as u8]);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failed_restore_is_retried_until_success() {
        let pending = AtomicBool::new(true);
        restore_pending(&pending, || Err(windows::core::Error::empty()));
        assert!(pending.load(Ordering::SeqCst));
        restore_pending(&pending, || Ok(()));
        restore_pending(&pending, || panic!("already restored"));
    }

    #[test]
    fn dot_is_centred_and_clear_outside() {
        for (size, scale) in [(32, 1.0), (48, 1.5), (64, 3.0)] {
            let p = dot_pixels(size, scale);
            let at = |x: usize, y: usize| &p[(y * size + x) * 4..][..4];
            assert_eq!(at(size / 2, size / 2), [64, 64, 64, 255]);
            assert_eq!(at(0, 0), [0, 0, 0, 0]);
            assert_eq!(at(size - 1, size / 2), [0, 0, 0, 0]);
            assert!(p.chunks_exact(4).all(|c| c[0] <= c[3]));
        }
    }
}
