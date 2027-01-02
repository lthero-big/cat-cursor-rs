//! 打开显卡。桌面上的角色和设置窗口都用这里，两边才不会选到不同的显卡接口。
use std::sync::{Arc, Mutex};

/// Windows 上只用 DX12、macOS 上只用 Metal：透明窗口需要原生后端，也避免同一程序再载入其他显卡驱动。
pub fn instance() -> wgpu::Instance {
    let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
    if cfg!(windows) {
        descriptor.backends = wgpu::Backends::DX12;
        descriptor.backend_options.dx12.presentation_system = wgpu::Dx12SwapchainKind::DxgiFromVisual;
    } else if cfg!(target_os = "macos") {
        descriptor.backends = wgpu::Backends::METAL;
    }
    wgpu::Instance::new(descriptor)
}

/// 显卡第一次出错的原因。出错后设备不能再用，要整个重建。
#[derive(Clone, Default)]
pub struct Fault(Arc<Mutex<Option<String>>>);

impl Fault {
    pub fn set(&self, reason: impl ToString) {
        let mut slot = self.0.lock().unwrap_or_else(|e| e.into_inner());
        slot.get_or_insert_with(|| reason.to_string());
    }

    pub fn get(&self) -> Option<String> {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
}

pub struct Opened {
    pub adapter: wgpu::Adapter,
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub fault: Fault,
    /// 显卡名称和接口，写日志用。
    pub name: String,
}

/// 优先用省电的显卡，没有显卡时用系统自带的软件渲染。`software` 为 `true` 时直接用软件渲染。
/// `wanted` 是有就启用、没有也不要紧的功能。
pub fn open(
    instance: &wgpu::Instance,
    surface: Option<&wgpu::Surface<'_>>,
    software: bool,
    wanted: wgpu::Features,
) -> Result<Opened, String> {
    let pick = |force_fallback_adapter| {
        pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::LowPower,
            force_fallback_adapter,
            compatible_surface: surface,
            ..Default::default()
        }))
    };
    let adapter = if software { pick(true) } else { pick(false).or_else(|_| pick(true)) }
        .map_err(|e| format!("找不到可用的显卡或软件渲染器（{e}）"))?;
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        required_limits: wgpu::Limits::downlevel_defaults(),
        required_features: adapter.features() & wanted,
        memory_hints: wgpu::MemoryHints::MemoryUsage,
        ..Default::default()
    }))
    .map_err(|e| format!("显卡无法启动（{e}）"))?;
    // 驱动更新或崩溃时只做标记，由调用者重建；默认行为是直接 panic。
    let fault = Fault::default();
    let lost = fault.clone();
    device.set_device_lost_callback(move |reason, text| lost.set(format!("设备丢失：{reason:?} {text}")));
    let error = fault.clone();
    device.on_uncaptured_error(Arc::new(move |e: wgpu::Error| error.set(e)));
    let info = adapter.get_info();
    let name = format!("{} ({:?}, {:?})", info.name, info.backend, info.device_type);
    Ok(Opened { adapter, device, queue, fault, name })
}
