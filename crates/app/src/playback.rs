//! 内置的固定操作，用来公平比较两个版本：不读用户的鼠标，也不移动真实光标。
use crate::scene::Scene;
use cat_core::{math::P2, Act, MouseSample, Outfit, Plaything, Slot, Wardrobe, Worn};

/// 各段的名称和时长（秒）。开头的准备段不计入结果。
pub const SEGMENTS: [(&str, f64); 10] = [
    ("准备", 1.),
    ("跟随", 4.),
    ("停手", 2.6),
    ("点击", 2.4),
    ("翻滚", 1.6),
    ("气泡", 1.6),
    ("穿满服装", 4.),
    ("玩玩具", 3.2),
    ("踩键盘", 1.8),
    ("毛线球停住", 2.),
];
const CIRCLE: f64 = 2.; // 绕一圈的时间；移动段都是它的整数倍，所以会回到起点

/// 这一帧的操作。
#[derive(Debug, Default)]
pub struct Step {
    pub label: &'static str,
    /// 光标离起点多远，逻辑像素，y 向下。
    pub offset: (f64, f64),
    pub left_clicks: u32,
    pub right_clicks: u32,
    pub scroll: f64,
    pub volume: Option<f32>,
    /// 有人在打字。
    pub zone: Option<cat_core::KeyZone>,
    /// 毛线球应在桌面上。
    pub ball: bool,
}

impl Step {
    pub fn sample(&self, p: P2) -> MouseSample {
        MouseSample {
            p,
            left_clicks: self.left_clicks,
            right_clicks: self.right_clicks,
            scroll: self.scroll,
            volume: self.volume,
            typed: self.zone.is_some(),
            key_zone: self.zone,
            ..Default::default()
        }
    }
}

#[derive(Default)]
pub struct Playback {
    last: Option<(usize, f64)>,
}

impl Playback {
    /// 从开始起过了 `time` 秒。全部结束后返回 `None`。
    pub fn step(&mut self, time: f64, scene: &mut Scene) -> Option<Step> {
        let (mut index, mut t) = (0, time);
        while t >= SEGMENTS.get(index)?.1 {
            t -= SEGMENTS[index].1;
            index += 1;
        }
        let entered = self.last.is_none_or(|l| l.0 != index);
        let before = if entered { -1. } else { self.last.unwrap().1 };
        self.last = Some((index, t));
        // 每隔 `every` 秒发生一次，返回这一帧是否轮到以及是第几次。
        let beat = |every: f64| {
            let n = (t / every).floor();
            (n > (before / every).floor()).then_some(n as u32)
        };
        let label = SEGMENTS[index].0;
        let mut step = Step { label, ..Default::default() };
        if entered {
            scene.wear(&if label == "穿满服装" { full_outfit() } else { scene.character.outfit.clone() });
            scene.cat.toy = Plaything::None;
            scene.cat.keyboard_interact = label == "踩键盘";
        }
        match label {
            "跟随" => step.offset = circle(t),
            "点击" => match beat(0.4) {
                Some(n) if n % 2 == 0 => step.left_clicks = 1,
                Some(_) => step.right_clicks = 1,
                None => {}
            },
            "翻滚" => step.scroll = if beat(0.15).is_some() { 1. } else { 0. },
            "气泡" => step.volume = beat(0.8).map(|n| 0.4 + 0.5 * n as f32),
            // 前一圈跑动，之后停住
            "穿满服装" if t < CIRCLE => step.offset = circle(t),
            "玩玩具" => {
                if let Some(n) = beat(1.6) {
                    let toy = if n == 0 { Plaything::Yarn } else { Plaything::Feather };
                    (scene.cat.toy, scene.cat.state.toys) = (toy.clone(), toy);
                    // 直接当作已经安静了足够久，不用真的等。
                    scene.cat.calm = 14.2;
                    scene.cat.state.play(Act::Play, true);
                }
            }
            "踩键盘" => step.zone = beat(0.033).map(|n| cat_core::KeyZone::ALL[n as usize % 15]),
            "毛线球停住" => step.ball = true,
            _ => {}
        }
        Some(step)
    }
}

/// 横放的 8 字。
fn circle(t: f64) -> (f64, f64) {
    let q = t / CIRCLE * std::f64::consts::TAU;
    (260. * q.sin(), 110. * (2. * q).sin())
}

/// 六个部位都穿上，每次都一样。
pub fn full_outfit() -> Outfit {
    let mut outfit = Outfit::default();
    for slot in Slot::ALL {
        let most = Wardrobe::builtin().in_slot(slot).max_by_key(|g| g.shapes.iter().map(|s| s.cost()).sum::<usize>());
        outfit.set(slot, most.map(|g| Worn::new(&g.id)));
    }
    outfit
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::options::{Display, Options};
    use cat_core::math::p2;

    /// 按 60 帧放完，每一段都真的出现了要测的画面。
    #[test]
    fn every_segment_shows_what_it_measures() {
        let all = cat_core::builtins();
        let mut scene = Scene::new(&all[0], 1, &Default::default());
        scene.cat.jump(p2(0., 0.));
        let options = Options { display: Display::Wgpu, follow: 24., follow_dragging: 40. };
        let (mut play, mut seen, mut n) = (Playback::default(), std::collections::BTreeSet::new(), 0);
        while let Some(step) = play.step(n as f64 / 60., &mut scene) {
            scene.step(1. / 60., &step.sample(p2(step.offset.0, -step.offset.1)), options);
            seen.insert((step.label, format!("{:?}", scene.cat.state.act)));
            if step.label == "踩键盘" && scene.keyboard().is_some() {
                seen.insert(("踩键盘", "看得到键盘".into()));
            }
            if step.label == "玩玩具" && scene.cat.state.act == Act::Play && scene.toy().is_some() {
                seen.insert(("玩玩具", "看得到玩具".into()));
            }
            n += 1;
        }
        for (label, act) in [
            ("跟随", "Run"),
            ("停手", "Idle"),
            ("点击", "LeftPaw"),
            ("点击", "RightPaw"),
            ("翻滚", "Roll"),
            ("气泡", "Meow"),
            ("穿满服装", "Run"),
            ("玩玩具", "看得到玩具"),
            ("踩键盘", "看得到键盘"),
        ] {
            assert!(seen.contains(&(label, act.into())), "{label} 没有 {act}：{seen:?}");
        }
        let total: f64 = SEGMENTS.iter().map(|s| s.1).sum();
        assert!(total <= 25., "两个版本加上启动要在一分钟内跑完");
        assert_eq!(scene.wear(&full_outfit()), Vec::<String>::new());
    }
}
