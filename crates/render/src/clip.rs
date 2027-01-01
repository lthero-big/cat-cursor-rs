//! 算出角色在贴图上可能有颜色的范围，范围外不用让显卡计算。
use crate::View;
use cat_core::{
    quadruped::{Prim, RigFrame},
    PictureFrame,
};

/// 影子从骨头的影子往外最多扩散多远：渐变 9，融合 6。
const SHADOW: f32 = 15.0;

/// 左、上、宽、高，像素。包括描边、外圈光晕、影子和服装。
pub(crate) fn bounds(f: &RigFrame, v: View, target: wgpu::Extent3d) -> [u32; 4] {
    // 描边外面有 3.5 宽的光晕；两段骨头融合时，外形最多向外鼓出融合半径那么多。
    let blend = f.prims.iter().fold(0.0, |k: f32, p| k.max(p.up[3]));
    let edge = f.uniforms.p1[1] + 3.5f32.max(0.65 / v.scale) + blend;
    let (mut low, mut high) = ([f32::MAX; 2], [f32::MIN; 2]);
    let mut add = |x: f32, y: f32, rx: f32, ry: f32| {
        low = [low[0].min(x - rx), low[1].min(y - ry)];
        high = [high[0].max(x + rx), high[1].max(y + ry)];
    };
    for p in &f.prims {
        let r = p.a[3].max(p.b[3]);
        for q in [p.a, p.b] {
            add(q[0], q[1], r + edge, r + edge);
        }
        // 着色器里影子的半径是骨头的 0.85，上下压扁到 1 / 2.1
        let r = r * 0.85 + SHADOW;
        add(p.sh[0], p.sh[1], r, r / 2.1);
        add(p.sh[2], p.sh[3], r, r / 2.1);
    }
    let drape_edge = f.uniforms.p1[1] + 3.5f32.max(0.65 / v.scale) + 0.5;
    for d in &f.uniforms.drapes {
        if d.top[3] <= 0.0 {
            continue;
        }
        let aspect = d.fwd[3].max(0.5);
        for (c, r) in [(d.top, d.top[3]), (d.bot, d.bot[3])] {
            let rx = (r * aspect * d.fwd[0]).hypot(r * d.left[0]) + drape_edge;
            let ry = (r * aspect * d.fwd[1]).hypot(r * d.left[1]) + drape_edge;
            add(c[0], c[1], rx, ry);
        }
        let sh_a = aspect.max(1.0);
        let st = d.top[3] * sh_a * 0.85 + SHADOW;
        let sb = d.bot[3] * sh_a * 0.85 + SHADOW;
        add(d.sh[0], d.sh[1], st, st / 2.1);
        add(d.sh[2], d.sh[3], sb, sb / 2.1);
    }
    pixels(low, high, v, target)
}

/// 图片角色的范围：贴纸和影子。
pub(crate) fn picture_bounds(f: &PictureFrame, v: View, target: wgpu::Extent3d) -> [u32; 4] {
    let (sin, cos) = f.rotation.sin_cos();
    let [w, h] = [f.side * f.scale[0], f.side * f.scale[1]];
    let [left, bottom, width, height] = f.shadow;
    let (mut low, mut high) = ([left, bottom], [left + width, bottom + height]);
    for (x, y) in [(-0.5, -f.foot), (0.5, -f.foot), (-0.5, 1.0 - f.foot), (0.5, 1.0 - f.foot)] {
        let (x, y) = (x * w, y * h);
        let at = [f.at[0] + x * cos - y * sin, f.at[1] + x * sin + y * cos];
        for i in 0..2 {
            low[i] = low[i].min(at[i]);
            high[i] = high[i].max(at[i]);
        }
    }
    pixels(low, high, v, target)
}

/// 画布上的范围换成贴图上的：左、上、宽、高。
fn pixels(low: [f32; 2], high: [f32; 2], v: View, target: wgpu::Extent3d) -> [u32; 4] {
    // 多留 2 个像素：抗锯齿会看相邻的像素
    let x = |x: f32, out: f32| ((x - v.origin[0]) * v.scale + out).clamp(0.0, target.width as f32) as u32;
    let y = |y: f32, out: f32| {
        (v.height as f32 - (y - v.origin[1]) * v.scale + out).clamp(0.0, target.height as f32) as u32
    };
    let (left, right) = (x(low[0], -2.0), x(high[0], 3.0));
    let (top, bottom) = (y(high[1], -2.0), y(low[1], 3.0));
    [left, top, right.saturating_sub(left), bottom.saturating_sub(top)]
}

/// 包住整段骨头的圆的半径，圆心在两端中点。着色器用它快速跳过离得远的骨头。
pub(crate) fn reach(p: &Prim) -> f32 {
    (p.b[0] - p.a[0]).hypot(p.b[1] - p.a[1]) * 0.5 + p.a[3].max(p.b[3])
}
