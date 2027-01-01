#![cfg_attr(not(target_arch = "wasm32"), allow(dead_code, unused_imports))]

use cat_core::{
    math::p2,
    Act, Body, Character, Drawing, Follower, Gaze, IdleMove, MouseSample, MoveLibrary, Puppet, Rng, State, Wardrobe,
    ORIGIN,
};
#[cfg(target_arch = "wasm32")]
use cat_render::WebRigRenderer;
use cat_render::View;
use serde_json::json;
use wasm_bindgen::prelude::*;
use web_sys::HtmlCanvasElement;

/// 暴露给网页的真实角色与统计信息，全部直接来自 `cat-core`，不手写假数据。
#[wasm_bindgen]
pub fn catalog_json() -> String {
    let chars = cat_core::builtins();
    let wardrobe = Wardrobe::builtin();
    let items: Vec<_> = chars
        .iter()
        .map(|c| {
            json!({
                "id": c.id,
                "name": c.name,
                "category": c.category.key(),
                "category_name": c.category.name(),
                "word": c.word,
            })
        })
        .collect();
    json!({
        "character_count": chars.len(),
        "outfit_count": wardrobe.items().len(),
        "idle_move_count": MoveLibrary::builtin().items().len(),
        "act_count": Act::ALL.len(),
        "characters": items,
    })
    .to_string()
}

struct StagePet {
    character_id: String,
    puppet: Puppet,
    state: State,
    rng: Rng,
    /// 当前舞台角色的展示性闲置动作。
    idle_move: Option<IdleMove>,
    /// 切换动物时的过渡侧身偏转与起跳弧度（0..1，前后滚动可逆）。
    transition_yaw: f32,
    transition_hop: f32,
    base_heading: f32,
    /// 首屏滑向“橘猫”时的走动驱动（由滑动进度控制，停住时自然切回待机）。
    scroll_walk_active: bool,
    scroll_walk_phase: f32,
    time: f32,
    /// 首帧对齐静态图用：第一帧直接以 t=0、heading=-1.12 静止姿态对齐，无跳动。
    first_frame_pending: bool,
}

impl StagePet {
    fn new(c: &Character) -> Self {
        let mut state = State::default();
        state.heading = -1.12;
        state.play(Act::Idle, false);
        let mut puppet = Puppet::new(c);
        puppet.snap(&state);
        Self {
            character_id: c.id.clone(),
            puppet,
            state,
            rng: Rng::new(0xD35C_9A01),
            idle_move: MoveLibrary::builtin().get("sway").cloned(),
            transition_yaw: 0.0,
            transition_hop: 0.0,
            base_heading: -1.12,
            scroll_walk_active: false,
            scroll_walk_phase: 0.0,
            time: 0.0,
            first_frame_pending: true,
        }
    }

    fn switch_character(&mut self, c: &Character, keep_heading: f32) {
        if self.character_id == c.id {
            return;
        }
        self.character_id = c.id.clone();
        self.puppet = Puppet::new(c);
        self.state.heading = keep_heading;
        self.puppet.snap(&self.state);
    }
}

struct CursorPet {
    character_id: String,
    follower: Follower,
    puppet: Puppet,
    initialized: bool,
    /// 非滚动触发（如点击切换按钮）时的短促同步过渡脉冲（0..1），避免硬切。
    switch_pulse: f32,
}

impl CursorPet {
    fn new(c: &Character) -> Self {
        let mut follower = Follower::new(c.anchor, 0xCA70_5056);
        follower.size = 0.62;
        follower.allow_sleep = true;
        follower.idle_moves = true;
        follower.bat_cursor = true;
        let mut puppet = Puppet::new(c);
        puppet.snap(&follower.state);
        Self { character_id: c.id.clone(), follower, puppet, initialized: false, switch_pulse: 0.0 }
    }

    /// 切换动物与服装，但完整保留位置、速度、朝向与跟随状态，绝不打断追光标。
    fn switch_character(&mut self, c: &Character, in_scroll_arc: bool) {
        if self.character_id == c.id {
            return;
        }
        self.character_id = c.id.clone();
        self.follower.anchor = c.anchor;
        self.puppet = Puppet::new(c);
        self.puppet.snap(&self.follower.state);
        if !in_scroll_arc {
            self.switch_pulse = 1.0;
        }
    }
}

#[cfg(target_arch = "wasm32")]
#[wasm_bindgen]
pub struct DeskPawEngine {
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    device: wgpu::Device,
    queue: wgpu::Queue,
    renderer: WebRigRenderer,
    backend_name: String,
    shader_compile_ms: f64,
    characters: Vec<Character>,
    stage: StagePet,
    cursor: CursorPet,
    /// 当前画布逻辑尺寸（CSS 像素）和设备像素比。
    css_w: f32,
    css_h: f32,
    dpr: f32,
    /// 舞台角色摆放位置（CSS 像素，y 向下）、骨骼缩放与顶栏裁剪上界。
    stage_visible: bool,
    stage_cx: f32,
    stage_feet_y: f32,
    stage_scale: f32,
    stage_clip_top: f32,
    /// 光标宠物开关与最新指针采样。
    cursor_enabled: bool,
    pointer_x: f32,
    pointer_y: f32,
    left_down: bool,
    right_down: bool,
    left_clicks: u32,
    right_clicks: u32,
    scroll_accum: f64,
    over_text: bool,
    reduced_motion: bool,
}

#[cfg(target_arch = "wasm32")]
#[wasm_bindgen]
impl DeskPawEngine {
    /// 初始化单个共享 WebGL2 / WebGPU 上下文并只编译四足角色的一条着色器管线。
    #[wasm_bindgen]
    pub async fn create(canvas: HtmlCanvasElement) -> Result<DeskPawEngine, JsValue> {
        let characters = cat_core::builtins();
        if characters.is_empty() {
            return Err(JsValue::from_str("没有找到内置角色"));
        }

        let (instance, surface, adapter) = Self::pick_adapter(&canvas)
            .await
            .map_err(|e| JsValue::from_str(&e))?;

        let info = adapter.get_info();
        let backend_name = format!("{} ({:?}, {:?})", info.name, info.backend, info.device_type);

        let limits = wgpu::Limits::downlevel_webgl2_defaults().using_resolution(adapter.limits());
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor {
                label: Some("deskpaw-web"),
                required_features: wgpu::Features::empty(),
                required_limits: limits,
                memory_hints: wgpu::MemoryHints::MemoryUsage,
                ..Default::default()
            })
            .await
            .map_err(|e| JsValue::from_str(&format!("无法打开图形设备：{e}")))?;

        device.on_uncaptured_error(std::sync::Arc::new(|err| {
            web_sys::console::error_1(&JsValue::from_str(&format!("WGPU ERROR: {err}")));
        }));

        let caps = surface.get_capabilities(&adapter);
        let format = caps
            .formats
            .iter()
            .copied()
            .find(|f| matches!(f, wgpu::TextureFormat::Rgba8Unorm | wgpu::TextureFormat::Bgra8Unorm))
            .or_else(|| caps.formats.first().copied())
            .ok_or_else(|| JsValue::from_str("画布没有可用像素格式"))?;

        let alpha_mode = [
            wgpu::CompositeAlphaMode::PreMultiplied,
            wgpu::CompositeAlphaMode::Auto,
            wgpu::CompositeAlphaMode::Inherit,
        ]
        .into_iter()
        .find(|m| caps.alpha_modes.contains(m))
        .unwrap_or(caps.alpha_modes[0]);

        let present_mode = if caps.present_modes.contains(&wgpu::PresentMode::Fifo) {
            wgpu::PresentMode::Fifo
        } else {
            caps.present_modes[0]
        };

        let width = canvas.width().max(1);
        let height = canvas.height().max(1);
        let mut config = surface
            .get_default_config(&adapter, width, height)
            .ok_or_else(|| JsValue::from_str("画布不支持默认配置"))?;
        config.usage = wgpu::TextureUsages::RENDER_ATTACHMENT;
        config.format = format;
        config.present_mode = present_mode;
        config.alpha_mode = alpha_mode;
        config.view_formats = vec![];
        config.desired_maximum_frame_latency = 2;
        surface.configure(&device, &config);

        let t0 = js_sys::Date::now();
        let renderer = WebRigRenderer::new(&device, &queue, format);
        let shader_compile_ms = (js_sys::Date::now() - t0).max(0.0);

        let initial = characters.iter().find(|c| c.id == "marmalade").unwrap_or(&characters[0]);
        let stage = StagePet::new(initial);
        let cursor = CursorPet::new(initial);
        let _ = instance;

        Ok(DeskPawEngine {
            surface,
            config,
            device,
            queue,
            renderer,
            backend_name,
            shader_compile_ms,
            characters,
            stage,
            cursor,
            css_w: width as f32,
            css_h: height as f32,
            dpr: 1.0,
            stage_visible: true,
            stage_cx: width as f32 * 0.5,
            stage_feet_y: height as f32 * 0.62,
            stage_scale: 1.4,
            stage_clip_top: 0.0,
            cursor_enabled: true,
            pointer_x: width as f32 * 0.5,
            pointer_y: height as f32 * 0.5,
            left_down: false,
            right_down: false,
            left_clicks: 0,
            right_clicks: 0,
            scroll_accum: 0.0,
            over_text: false,
            reduced_motion: false,
        })
    }

    async fn pick_adapter(
        canvas: &HtmlCanvasElement,
    ) -> Result<(wgpu::Instance, wgpu::Surface<'static>, wgpu::Adapter), String> {
        let mut errors = Vec::new();
        for (label, backends) in [("WebGL2", wgpu::Backends::GL), ("WebGPU", wgpu::Backends::BROWSER_WEBGPU)] {
            let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
                backends,
                ..wgpu::InstanceDescriptor::new_without_display_handle()
            });
            let target = wgpu::SurfaceTarget::Canvas(canvas.clone());
            let surface = match instance.create_surface(target) {
                Ok(s) => s,
                Err(e) => {
                    errors.push(format!("{label} 创建画布失败: {e}"));
                    continue;
                }
            };
            match instance
                .request_adapter(&wgpu::RequestAdapterOptions {
                    power_preference: wgpu::PowerPreference::LowPower,
                    force_fallback_adapter: false,
                    compatible_surface: Some(&surface),
                    ..Default::default()
                })
                .await
            {
                Ok(adapter) => return Ok((instance, surface, adapter)),
                Err(e) => errors.push(format!("{label} 找不到适配器: {e}")),
            }
        }
        Err(errors.join("；"))
    }

    #[wasm_bindgen]
    pub fn backend_info(&self) -> String {
        self.backend_name.clone()
    }

    #[wasm_bindgen]
    pub fn shader_compile_ms(&self) -> f64 {
        self.shader_compile_ms
    }

    #[wasm_bindgen]
    pub fn resize(&mut self, css_w: f32, css_h: f32, dpr: f32) {
        let dpr = dpr.clamp(1.0, 2.5);
        let max_dim = self.device.limits().max_texture_dimension_2d.max(1);
        let pw = ((css_w.max(1.0) * dpr).round() as u32).clamp(1, max_dim);
        let ph = ((css_h.max(1.0) * dpr).round() as u32).clamp(1, max_dim);
        self.css_w = css_w.max(1.0);
        self.css_h = css_h.max(1.0);
        self.dpr = pw as f32 / self.css_w;
        if self.config.width != pw || self.config.height != ph {
            self.config.width = pw;
            self.config.height = ph;
            self.surface.configure(&self.device, &self.config);
        }
    }

    #[wasm_bindgen]
    pub fn set_reduced_motion(&mut self, reduced: bool) {
        self.reduced_motion = reduced;
    }

    #[wasm_bindgen]
    pub fn set_cursor_enabled(&mut self, enabled: bool) {
        self.cursor_enabled = enabled;
    }

    #[wasm_bindgen]
    pub fn set_stage_layout(&mut self, visible: bool, cx: f32, feet_y: f32, scale: f32, clip_top: f32) {
        self.stage_visible = visible;
        self.stage_cx = cx;
        self.stage_feet_y = feet_y;
        self.stage_scale = scale.clamp(0.3, 4.5);
        self.stage_clip_top = clip_top.max(0.0);
    }

    /// 首屏滑向“橘猫”时的连续走动状态：由滚动进度直接驱动步态相位，停住时自然待机。
    #[wasm_bindgen]
    pub fn set_stage_walk(&mut self, active: bool, walk_phase: f32) {
        self.stage.scroll_walk_active = active;
        self.stage.scroll_walk_phase = walk_phase.rem_euclid(1.0);
    }

    /// 切换当前动物（舞台角色与光标宠物同步切换），并接收滚动驱动的过渡姿态参数。
    #[wasm_bindgen]
    pub fn set_showcase_state(
        &mut self,
        character_id: &str,
        idle_move_id: &str,
        transition_yaw: f32,
        transition_hop: f32,
        base_heading: f32,
    ) -> bool {
        let Some(idx) = self.characters.iter().position(|c| c.id == character_id) else {
            return false;
        };
        let c = self.characters[idx].clone();
        // 严格限制在正面/侧身半球 [-π + 0.24, -0.24]，交接发生在侧身起跳时，绝不露出无特征正背面。
        let target_heading = (base_heading + transition_yaw).clamp(-std::f32::consts::PI + 0.24, -0.24);
        let in_scroll_arc = transition_hop > 0.05;
        self.stage.switch_character(&c, target_heading);
        self.cursor.switch_character(&c, in_scroll_arc);
        self.stage.idle_move = MoveLibrary::builtin().get(idle_move_id).cloned();
        self.stage.transition_yaw = transition_yaw;
        self.stage.transition_hop = transition_hop.clamp(0.0, 1.0);
        self.stage.base_heading = base_heading;
        true
    }

    #[wasm_bindgen]
    pub fn trigger_stage_hop(&mut self) {
        self.stage.state.play(Act::Idle, true);
        self.stage.state.idle_move = MoveLibrary::builtin().get("hop").cloned();
    }

    #[wasm_bindgen]
    pub fn pointer_move(&mut self, x: f32, y: f32, over_text: bool) {
        self.pointer_x = x;
        self.pointer_y = y;
        self.over_text = over_text;
        if !self.cursor.initialized {
            self.cursor.initialized = true;
            let start = p2(f64::from(x) - 34.0, f64::from(self.css_h - y) - 10.0);
            self.cursor.follower.jump(start);
        }
    }

    #[wasm_bindgen]
    pub fn pointer_button(&mut self, button: i32, down: bool) {
        match button {
            0 => {
                if down && !self.left_down {
                    self.left_clicks = self.left_clicks.saturating_add(1);
                }
                self.left_down = down;
            }
            2 => {
                if down && !self.right_down {
                    self.right_clicks = self.right_clicks.saturating_add(1);
                }
                self.right_down = down;
            }
            _ => {}
        }
    }

    #[wasm_bindgen]
    pub fn wheel(&mut self, delta_y: f32) {
        let steps = (f64::from(delta_y) / 100.0).clamp(-6.0, 6.0);
        self.scroll_accum += steps;
    }

    #[wasm_bindgen]
    pub fn touch_tap(&mut self, x: f32, y: f32) {
        self.pointer_move(x, y, false);
        self.left_clicks = self.left_clicks.saturating_add(1);
    }

    /// 推进一帧逻辑并绘制到共享画布。
    #[wasm_bindgen]
    pub fn frame(&mut self, dt_secs: f32) -> Result<bool, JsValue> {
        let dt = dt_secs.clamp(0.001, 0.05);
        self.step_stage(dt);
        if self.cursor_enabled && self.cursor.initialized {
            self.step_cursor(dt);
        } else {
            self.left_clicks = 0;
            self.right_clicks = 0;
            self.scroll_accum = 0.0;
        }

        let output = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(frame) | wgpu::CurrentSurfaceTexture::Suboptimal(frame) => frame,
            wgpu::CurrentSurfaceTexture::Lost | wgpu::CurrentSurfaceTexture::Outdated => {
                self.surface.configure(&self.device, &self.config);
                return Ok(false);
            }
            wgpu::CurrentSurfaceTexture::Timeout | wgpu::CurrentSurfaceTexture::Occluded => return Ok(false),
            wgpu::CurrentSurfaceTexture::Validation => {
                return Err(JsValue::from_str("图形画布验证错误"));
            }
        };

        let target = output.texture.create_view(&Default::default());
        let mut drew_any = false;

        if self.stage_visible {
            if let Drawing::Rig(rig) = self.stage.puppet.draw(&self.stage.state) {
                let char_scale = self
                    .characters
                    .iter()
                    .find(|c| c.id == self.stage.character_id)
                    .map_or(1.0, |c| c.anchor.scale);
                let hop_lift_px = self.stage.transition_hop * 38.0 * self.stage_scale;
                let view = self.make_view(
                    self.stage_cx,
                    self.stage_feet_y - hop_lift_px,
                    self.stage_scale * char_scale,
                );
                let clip_top_px = (self.stage_clip_top * self.dpr).round().max(0.0) as u32;
                self.renderer.draw_clipped(&rig, &target, view, clip_top_px);
                drew_any = true;
            }
        }

        if self.cursor_enabled && self.cursor.initialized {
            if let Drawing::Rig(rig) = self.cursor.puppet.draw(&self.cursor.follower.state) {
                let feet_x = self.cursor.follower.pos.x as f32;
                let feet_y = self.css_h - self.cursor.follower.pos.y as f32;
                let pulse_arc = if self.reduced_motion {
                    0.0
                } else {
                    let click_arc = (self.cursor.switch_pulse * std::f32::consts::PI).sin().max(0.0);
                    self.stage.transition_hop.max(click_arc)
                };
                let base_scale = self.cursor.follower.scale() as f32;
                let scale = base_scale * (1.0 + 0.14 * pulse_arc);
                let hop_lift_px = pulse_arc * 18.0 * base_scale;
                let view = self.make_view(feet_x, feet_y - hop_lift_px, scale);
                if drew_any {
                    self.renderer.draw_over(&rig, &target, view);
                } else {
                    self.renderer.draw_clipped(&rig, &target, view, 0);
                }
                drew_any = true;
            }
        }

        if !drew_any {
            self.renderer.clear(&target);
        }

        self.queue.present(output);
        Ok(true)
    }

    fn make_view(&self, feet_css_x: f32, feet_css_y: f32, scale_css: f32) -> View {
        let scale = (scale_css * self.dpr).max(0.1);
        let feet_px_x = feet_css_x * self.dpr;
        let feet_px_y_up = (self.css_h - feet_css_y) * self.dpr;
        let origin = [ORIGIN.0 - feet_px_x / scale, ORIGIN.1 - feet_px_y_up / scale];
        View { scale, origin, height: self.config.height }
    }

    fn step_stage(&mut self, dt: f32) {
        let s = &mut self.stage;
        let yaw = if self.reduced_motion { 0.0 } else { s.transition_yaw };
        let desired_heading = (s.base_heading + yaw).clamp(-std::f32::consts::PI + 0.24, -0.24);

        // 第一帧与静态占位图严格逐像素对齐（Act::Idle, t=0, 无偏移），避免切换瞬间跳动。
        if s.first_frame_pending {
            s.first_frame_pending = false;
            s.state.heading = desired_heading;
            s.state.turn_rate = 0.0;
            s.state.gaze = Gaze::default();
            s.state.idle_move = None;
            s.state.play(Act::Idle, false);
            s.puppet.snap(&s.state);
            return;
        }

        s.time += dt;
        if self.reduced_motion {
            s.state.heading = desired_heading;
            s.state.turn_rate = 0.0;
            s.state.gaze = Gaze::default();
            s.state.idle_move = None;
            s.state.play(Act::Idle, false);
            s.puppet.snap(&s.state);
            return;
        }

        let diff = desired_heading - s.state.heading;
        let step_turn = diff * (1.0 - (-18.0 * dt).exp());
        s.state.heading = (s.state.heading + step_turn).clamp(-std::f32::consts::PI + 0.20, -0.20);
        s.state.turn_rate = (step_turn / dt).clamp(-10.0, 10.0);

        let dx = (self.pointer_x - self.stage_cx) / self.css_w.max(320.0);
        let dy = (self.stage_feet_y - 90.0 - self.pointer_y) / self.css_h.max(320.0);
        let gaze_w = (1.0 - s.transition_hop * 1.4).clamp(0.0, 1.0) * 0.65;
        s.state.gaze = Gaze {
            yaw: (-dx * 1.1).clamp(-0.55, 0.55),
            up: (dy * 0.55).clamp(-0.25, 0.35),
            weight: gaze_w,
        };

        if s.transition_hop > 0.08 {
            if s.state.act != Act::Run {
                s.state.play(Act::Run, false);
            }
            s.state.gait = 2.6;
            s.state.step(dt, &mut s.rng);
        } else if s.scroll_walk_active {
            // 首屏滑向“橘猫”中途：由滑动进度驱动轻快走动步态，往回滑同样可逆。
            if s.state.act != Act::Walk {
                s.state.play(Act::Walk, false);
            }
            s.state.gait = 0.0;
            s.state.step(dt, &mut s.rng);
            s.state.phase = s.scroll_walk_phase;
        } else {
            if s.state.act != Act::Idle {
                s.state.play(Act::Idle, false);
            }
            if let Some(mv) = &s.idle_move {
                if s.state.idle_move.as_ref() != Some(mv) || s.state.t >= mv.duration() {
                    s.state.play(Act::Idle, true);
                    s.state.idle_move = Some(mv.clone());
                }
            }
            s.state.step(dt, &mut s.rng);
        }
        s.puppet.tick(&s.state, dt);
    }

    fn step_cursor(&mut self, dt: f32) {
        if self.cursor.switch_pulse > 0.0 {
            self.cursor.switch_pulse = (self.cursor.switch_pulse - dt / 0.36).max(0.0);
        }
        let sample = MouseSample {
            p: p2(f64::from(self.pointer_x), f64::from(self.css_h - self.pointer_y)),
            left: self.left_down,
            right: self.right_down,
            left_clicks: self.left_clicks,
            right_clicks: self.right_clicks,
            scroll: self.scroll_accum,
            small: self.over_text,
            ..MouseSample::default()
        };
        self.left_clicks = 0;
        self.right_clicks = 0;
        self.scroll_accum = 0.0;
        self.cursor.follower.step(f64::from(dt), &sample, &mut self.cursor.puppet);
    }

    /// 供调试和自动化验证读取当前两处角色状态及屏幕位置。
    #[wasm_bindgen]
    pub fn debug_state_json(&self) -> String {
        let counts = self.renderer.counts();
        let hop_lift_px = self.stage.transition_hop * 38.0 * self.stage_scale;
        json!({
            "backend": self.backend_name,
            "shader_compile_ms": self.shader_compile_ms,
            "counts": {
                "submits": counts.submits,
                "draws": counts.draws,
                "shaded": counts.shaded,
            },
            "stage": {
                "character": self.stage.character_id,
                "act": format!("{:?}", self.stage.state.act),
                "heading": self.stage.state.heading,
                "visible": self.stage_visible,
                "cx": self.stage_cx,
                "feet_y": self.stage_feet_y - hop_lift_px,
                "scale": self.stage_scale,
            },
            "cursor": {
                "character": self.cursor.character_id,
                "enabled": self.cursor_enabled,
                "initialized": self.cursor.initialized,
                "act": format!("{:?}", self.cursor.follower.state.act),
                "x": self.cursor.follower.pos.x,
                "y": self.css_h as f64 - self.cursor.follower.pos.y,
                "idle": self.cursor.follower.idle,
            }
        })
        .to_string()
    }
}
