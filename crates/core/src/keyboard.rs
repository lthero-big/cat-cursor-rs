//! 小键盘按角色视角从远到近排列，每排从左到右。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyZone(u8);

impl KeyZone {
    pub const ALL: [Self; 15] = {
        let mut zones = [Self(0); 15];
        let mut i = 0;
        while i < zones.len() {
            zones[i] = Self(i as u8);
            i += 1;
        }
        zones
    };
    pub const SPACE: Self = Self(13);
    pub const REST: [Self; 2] = [Self(7), Self(10)];

    pub fn left(self) -> bool {
        matches!(self.0, 0..=2 | 6..=8 | 12 | 13)
    }

    /// 前向、左向中心坐标与两个方向的半径。落爪和键帽共用。
    pub fn geometry(self) -> (f32, f32, f32, f32) {
        match self.0 {
            12 => (30., 20.3, 2.4, 5.5),
            13 => (30., 0., 2.4, 13.6),
            14 => (30., -20.3, 2.4, 5.5),
            n => (if n < 6 { 43.05 } else { 36.55 }, 22. - 8.8 * (n % 6) as f32, 2.55, 3.85),
        }
    }
}
