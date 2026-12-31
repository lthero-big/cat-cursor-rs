use super::*;

/// 可用工作区，y 向上。每个显示器单独传入，避免把宠物放进屏幕间的空隙。
#[derive(Clone, Copy, Debug)]
pub struct Screen {
    pub min: P2,
    pub max: P2,
}

#[derive(Clone, Copy, Debug)]
pub struct Food {
    pub pos: P2,
    pub age: f64,
}

impl Follower {
    /// None 表示跟随。桌宠觅食期间仍返回原来的落脚点，供设置保存。
    pub fn home(&self) -> Option<P2> {
        self.home
    }

    /// 换显示器时保持桌面上的物理位置，包括拖动起点和未吃完的食物。
    pub fn rescale_desktop(&mut self, ratio: f64) {
        let scale = |p: P2| p2(p.x * ratio, p.y * ratio);
        self.jump(scale(self.pos));
        self.home = self.home.map(scale);
        if let Some(p) = &mut self.pause {
            p.origin = scale(p.origin);
        }
        self.game.rescale(scale);
        if let Some(b) = &mut self.ball {
            (b.pos, b.vel) = (scale(b.pos), scale(b.vel));
            b.area = b.area.map(|s| Screen { min: scale(s.min), max: scale(s.max) });
        }
        self.grab = self.grab.map(|(start, origin)| (scale(start), scale(origin)));
        if let Some(food) = &mut self.food {
            food.pos = scale(food.pos);
        }
    }

    pub fn grabbed(&self) -> bool {
        self.grab.is_some()
    }

    /// 切换到桌宠时传当前 pos 或从设置恢复的坐标。切回跟随传 None。
    pub fn set_home(&mut self, home: Option<P2>) {
        if self.state.act == Act::Eat {
            self.food = None;
        }
        self.cue = None;
        self.stop_ball();
        let returning = self.home.is_some() && home.is_none();
        self.home = home;
        self.pause = None;
        self.hurry = false;
        self.chasing = returning;
        self.chase_speed = 0.;
        self.state.bat = None;
        if let Some(p) = home {
            self.pos = p;
            self.shrink = 1.0;
        }
        self.grab = None;
        self.last = None;
        self.trail = returning.then_some(self.pos);
        self.down_at = None;
        self.dragging = false;
        self.velocity = 0.0;
        self.scroll_idle = 9.0;
        self.reversals.clear();
        self.run_x = 0.0;
        self.idle = 0.0;
        self.calm = 0.0;
        self.reset_idle_move_timer();
        self.clear_typing();
        self.state.held = false;
        self.state.push = 0.0;
        self.state.turn_rate = 0.0;
        self.state.play(Act::Idle, true);
    }

    /// 恢复、放下或显示器改变后调用。预留身体空间，极小工作区取中点。
    pub fn fit_home(&mut self, screens: &[Screen]) {
        let Some(p) = self.home else { return };
        let k = self.scale();
        let clamp = |v: f64, a: f64, b: f64| if a <= b { v.clamp(a, b) } else { (a + b) * 0.5 };
        let distance = |q: &P2| hypot(q.x - p.x, q.y - p.y);
        let nearest = screens
            .iter()
            .map(|s| {
                p2(
                    clamp(p.x, s.min.x + 60.0 * k, s.max.x - 60.0 * k),
                    clamp(p.y, s.min.y + 20.0 * k, s.max.y - 110.0 * k),
                )
            })
            .min_by(|a, b| distance(a).total_cmp(&distance(b)));
        if let Some(q) = nearest.filter(|q| *q != p) {
            self.set_home(Some(q));
        }
    }

    /// 身体和头部的近似热区，排除画布透明边缘。
    pub fn hit_test(&self, p: P2) -> bool {
        let k = self.scale();
        let x = (p.x - self.pos.x) / k;
        let y = (p.y - self.pos.y) / k - if self.state.act == Act::Lift { 16.0 } else { 0.0 };
        hypot(x / 36.0, (y - 29.0) / 34.0) <= 1.0 || hypot(x - 20.0 * cos(self.state.heading) as f64, y - 54.0) <= 26.0
    }

    pub fn food(&self) -> Option<Food> {
        self.food
    }

    pub fn feed(&mut self, pos: P2) -> bool {
        if self.food.is_some() || !pos.x.is_finite() || !pos.y.is_finite() {
            return false;
        }
        self.food = Some(Food { pos, age: 0.0 });
        true
    }

    pub(super) fn age_food(&mut self, dt: f64) {
        if let Some(f) = &mut self.food {
            f.age += dt;
            if f.age >= 60.0 && self.state.act != Act::Eat {
                self.food = None;
            }
        }
    }

    pub(super) fn eating(&mut self) -> bool {
        if self.state.act != Act::Eat {
            return false;
        }
        if !self.state.finished() {
            return true;
        }
        self.food = None;
        self.state.play(Act::Idle, false);
        false
    }

    pub(super) fn try_bite(&mut self, dt: f64) -> bool {
        let Some(f) = self.food else { return false };
        if hypot(f.pos.x - self.pos.x, f.pos.y - self.pos.y) > 40.0 * self.scale() {
            return false;
        }
        self.idle = 0.0;
        self.calm = 0.0;
        self.reset_idle_move_timer();
        let (dx, dy) = (f.pos.x - self.pos.x, f.pos.y - self.pos.y);
        if hypot(dx, dy) > self.scale() {
            self.face(libm::atan2(dy / 0.62, dx) as f32, dt);
        }
        self.hit(Act::Eat);
        true
    }

    pub(super) fn face(&mut self, target: f32, dt: f64) {
        let max = self.state.turn_limit(dt as f32);
        let delta = wrap_angle(target - self.state.heading) * ease(10.0, dt) as f32;
        self.state.heading = wrap_angle(self.state.heading + delta.clamp(-max, max));
    }

    fn walk_to(&mut self, p: P2, dt: f64) {
        let dx = p.x - self.pos.x;
        let dy = p.y - self.pos.y;
        let distance = hypot(dx, dy);
        let step = dt * 145.0 * self.scale();
        if distance <= step {
            self.pos = p;
        } else {
            self.pos.x += dx * step / distance;
            self.pos.y += dy * step / distance;
        }
        self.face(libm::atan2(dy / 0.62, dx) as f32, dt);
        self.state.gait = 2.4;
        self.state.play(Act::Walk, false);
    }

    pub(super) fn desktop(&mut self, dt: f64, m: &MouseSample, body: &mut impl Body) {
        let home = self.home.unwrap();
        let last = self.last.replace(m.p).unwrap_or(m.p);
        let k = self.scale();
        self.gap = hypot(m.p.x - self.pos.x, m.p.y - self.pos.y);
        if self.eating() {
            self.clear_typing();
            return;
        }
        let over = self.hit_test(m.p);
        // 点在球上是抓球，不是抓角色。
        if over && m.left_clicks > 0 && !self.ball.is_some_and(|b| b.grabbed) {
            self.stop_ball();
            self.grab = Some((m.p, self.pos));
        }
        if let Some((start, origin)) = self.grab {
            self.idle = 0.0;
            self.calm = 0.0;
            self.clear_typing();
            let dx = m.p.x - start.x;
            let dy = m.p.y - start.y;
            if self.state.act == Act::Lift || hypot(dx, dy) > 6.0 {
                self.pos = p2(origin.x + dx, origin.y + dy);
                if m.left {
                    self.state.play(Act::Lift, false);
                } else {
                    self.set_home(Some(self.pos));
                }
            } else if !m.left {
                self.grab = None;
                self.state.loudness = 0.6;
                self.hit(Act::Meow);
            }
            return;
        }
        if let Some(f) = self.food {
            self.stop_ball();
            self.clear_typing();
            if !self.try_bite(dt) {
                self.walk_to(f.pos, dt);
            }
            return;
        }
        if self.play_ball(dt, m) {
            return;
        }
        if self.pos != home {
            self.clear_typing();
            self.walk_to(home, dt);
            return;
        }
        if self.gap < 160.0 * k {
            let target = if self.state.bat.is_some() {
                // 扒拉时正对光标，爪子才不会穿过身体。
                libm::atan2((m.p.y - home.y) / CAM_SIN as f64, m.p.x - home.x) as f32
            } else {
                libm::atan2(m.p.y - home.y - 35.0 * k, m.p.x - home.x) as f32
            };
            self.face(target, dt);
        }
        let shake = if over && self.hit_test(last) {
            self.shake(dt, m.p.x - last.x, false).map(|_| Act::Purr)
        } else {
            self.run_x = 0.0;
            self.reversals.clear();
            None
        };
        if over && m.p != last {
            self.idle = 0.0;
            self.calm = 0.0;
            self.reset_idle_move_timer();
        } else {
            self.idle += dt;
            self.calm += dt;
        }
        self.update_typing(dt, m.typed, shake.is_some());
        if self.typing_active {
            self.calm = 0.0;
            if self.gap >= 160.0 * k && sin(self.state.heading) > 0.0 {
                let front = if cos(self.state.heading) <= 0.0 { -2.35 } else { -0.8 };
                self.face(front, dt);
            }
        }
        // 仅复用闲置、抚摸与键盘互动逻辑，不把桌面上其他窗口的鼠标输入传给角色。
        self.choose(&MouseSample::default(), self.state.act, shake, false, 0.0, 0.0, k, body);
        self.fire_key_tap();
    }
}
