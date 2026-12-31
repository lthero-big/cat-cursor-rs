//! 判断独立小窗口的画面要不要重画。

/// 记住上次画的是什么。
#[derive(Debug)]
pub struct LastDrawn<T>(Option<T>);

impl<T: PartialEq> LastDrawn<T> {
    pub const fn new() -> Self {
        Self(None)
    }
    /// 与上次不同才返回 `true`。
    pub fn changed(&mut self, next: T) -> bool {
        if self.0.as_ref() == Some(&next) {
            return false;
        }
        self.0 = Some(next);
        true
    }
    /// 窗口收起后，下次一定要重画。
    pub fn forget(&mut self) {
        self.0 = None;
    }
}

/// 决定毛线球画面的全部因素：窗口位置、旋转和缩放。
pub fn yarn_look(yarn: &cat_effects::Yarn, scale: f64) -> (i32, i32, u32, u64) {
    let (x, y) = yarn.position();
    (x.round() as i32, y.round() as i32, (yarn.spin() as f32).to_bits(), scale.to_bits())
}

#[cfg(test)]
mod tests {
    use super::*;
    use cat_effects::{WorkArea, Yarn, YarnInput};

    #[test]
    fn a_resting_ball_is_not_redrawn() {
        let mut yarn = Yarn::new();
        yarn.toss_with_velocity(500., 500., 420., -80., 1.);
        let mut last = LastDrawn::new();
        let mut step = |yarn: &mut Yarn, cursor_x: f64, held: bool, just_pressed: bool, scale: f64| {
            let work_area = WorkArea::new(0., 0., 1920., 1040.);
            yarn.step(&YarnInput { cursor_x, cursor_y: 100., held, just_pressed, dt: 1. / 60., scale, work_area });
            last.changed(yarn_look(yarn, scale))
        };
        // 滚动时每帧都画
        assert!((0..30).all(|_| step(&mut yarn, 0., false, false, 1.)));
        while yarn.is_moving() {
            step(&mut yarn, 0., false, false, 1.);
        }
        step(&mut yarn, 0., false, false, 1.);
        // 停住后一分钟都不画
        assert_eq!((0..3600).filter(|_| step(&mut yarn, 0., false, false, 1.)).count(), 0);
        // 换到缩放比例不同的屏幕要重画
        assert!(step(&mut yarn, 0., false, false, 1.5));
        assert!(!step(&mut yarn, 0., false, false, 1.5));
        last.forget();
        assert!(last.changed(yarn_look(&yarn, 1.5)));
    }
}
