//! 测量显卡画角色用了多久。只在打开性能记录时使用。
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::Arc;

const FREE: u8 = 0;
const WAITING: u8 = 1;
const READY: u8 = 2;

struct Slot {
    buffer: wgpu::Buffer,
    state: Arc<AtomicU8>,
}

pub(crate) struct Timer {
    set: wgpu::QuerySet,
    resolve: wgpu::Buffer,
    /// 结果晚几帧才能读到，轮流使用；都占用时这一帧不测。
    slots: Vec<Slot>,
    /// 每个计数是多少毫秒。
    unit: f64,
}

impl Timer {
    /// 设备没有启用时间戳时返回 `None`。
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue) -> Option<Self> {
        if !device.features().contains(wgpu::Features::TIMESTAMP_QUERY) {
            return None;
        }
        let buffer = |usage| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("timer"),
                size: 16,
                usage,
                mapped_at_creation: false,
            })
        };
        Some(Self {
            set: device.create_query_set(&wgpu::QuerySetDescriptor {
                label: Some("timer"),
                ty: wgpu::QueryType::Timestamp,
                count: 2,
            }),
            resolve: buffer(wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC),
            slots: (0..6)
                .map(|_| Slot {
                    buffer: buffer(wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ),
                    state: Arc::new(AtomicU8::new(FREE)),
                })
                .collect(),
            unit: f64::from(queue.get_timestamp_period()) / 1e6,
        })
    }

    fn free(&self) -> Option<&Slot> {
        self.slots.iter().find(|s| s.state.load(Ordering::Acquire) == FREE)
    }

    pub fn writes(&self) -> Option<wgpu::RenderPassTimestampWrites<'_>> {
        self.free().map(|_| wgpu::RenderPassTimestampWrites {
            query_set: &self.set,
            beginning_of_pass_write_index: Some(0),
            end_of_pass_write_index: Some(1),
        })
    }

    /// 提交画面。画的时候用了 [`Timer::writes`]，就在后面接上取结果的命令。
    pub fn submit(&self, queue: &wgpu::Queue, mut encoder: wgpu::CommandEncoder) {
        let Some(slot) = self.free() else {
            queue.submit([encoder.finish()]);
            return;
        };
        encoder.resolve_query_set(&self.set, 0..2, &self.resolve, 0);
        encoder.copy_buffer_to_buffer(&self.resolve, 0, &slot.buffer, 0, 16);
        queue.submit([encoder.finish()]);
        slot.state.store(WAITING, Ordering::Release);
        let state = slot.state.clone();
        slot.buffer.map_async(wgpu::MapMode::Read, .., move |done| {
            state.store(if done.is_ok() { READY } else { FREE }, Ordering::Release);
        });
    }

    /// 取走已经得到的结果，毫秒。
    pub fn take(&self, device: &wgpu::Device) -> Vec<f32> {
        let _ = device.poll(wgpu::PollType::Poll);
        let mut out = Vec::new();
        for slot in self.slots.iter().filter(|s| s.state.load(Ordering::Acquire) == READY) {
            if let Ok(bytes) = slot.buffer.get_mapped_range(..) {
                let at = |i: usize| u64::from_le_bytes(bytes[i..i + 8].try_into().unwrap());
                out.push((at(8).saturating_sub(at(0)) as f64 * self.unit) as f32);
            }
            slot.buffer.unmap();
            slot.state.store(FREE, Ordering::Release);
        }
        out
    }
}
