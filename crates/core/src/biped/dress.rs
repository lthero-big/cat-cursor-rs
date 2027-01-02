//! 把服装挂接到两足骨骼上（含两脚鞋子方案 A、宽眼距眼镜精确对准与披风防穿模）。

use super::{
    rig::{rgb, Extra, Part, Rig, EYE_PITCH_COMP, EYE_SPHERE_R, UP},
    BipedSpec,
};
use crate::{
    math::*,
    quadruped::{CoatPaint, Drape, HoodPaint, Paint, Rgb},
    CoatMode, DrapeAnchor, Facing, Garment, Limb, Shape, Slot,
};

/// `dress` 返回的着装着色参数（染色、头套、连续上衣、解析垂坠面）。
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct DressedOut {
    pub paint: [Paint; 14],
    pub hood: HoodPaint,
    pub coat: [CoatPaint; 2],
    pub drapes: [Drape; 2],
}

/// 披风在身体局部坐标系中的精确圆台包络，供 `build_drape` 渲染与 `arms` 翅膀内收共用，保证零穿帮。
#[derive(Clone, Copy, Debug)]
pub(super) struct CloakHull {
    pub top_w: V3,
    pub bot_w: V3,
    pub fwd_local: V3,
    pub left_local: V3,
    pub n_local: V3,
    pub r_top: f32,
    pub r_bot: f32,
    pub aspect: f32,
}

fn dot3(a: V3, b: V3) -> f32 {
    a.x * b.x + a.y * b.y + a.z * b.z
}

impl CloakHull {
    /// 将位于披风侧方/后方的翅膀关节点平滑约束到披风椭圆形圆台内表面以内（留出 `margin` 安全余量）。
    pub(super) fn clamp_inside(&self, q: V3, rq: f32, margin: f32) -> V3 {
        let axis = self.bot_w - self.top_w;
        let h = dot3(axis, self.n_local);
        if h.abs() < 1.0 {
            return q;
        }
        let v_raw = dot3(q - self.top_w, self.n_local) / h;
        // 保持在顶盖下方至少 (rq + 2.0) 且不超出下摆，杜绝翅肘或翅尖从领口上方或下摆边缘顶穿
        let v_min = ((rq + 2.2) / h.abs()).clamp(0.14, 0.45);
        let v = v_raw.clamp(v_min, 0.88);
        let center = self.top_w + axis * v;
        let r_avail = (self.r_top + (self.r_bot - self.r_top) * v - rq - margin).max(2.0);
        let rel = q - center;
        let mut df = dot3(rel, self.fwd_local);
        let mut dl = dot3(rel, self.left_local);
        let rx = r_avail * self.aspect;
        let ry = r_avail;
        let e2 = (df / rx) * (df / rx) + (dl / ry) * (dl / ry);
        if e2 > 1.0 {
            let inv = 1.0 / e2.sqrt();
            df *= inv;
            dl *= inv;
        }
        center + self.fwd_local * df + self.left_local * dl
    }
}

/// 两足圆脸颊雪球头的精确有符号距离（与 `biped/rig.rs` 中两颗头胶囊 + `smin` 完全一致，单位为 `hs`）。
fn sd_capsule(p: V3, a: V3, b: V3, ra: f32, rb: f32) -> f32 {
    let ba = b - a;
    let l2 = dot3(ba, ba);
    let t = if l2 > 1e-6 { (dot3(p - a, ba) / l2).clamp(0.0, 1.0) } else { 0.0 };
    let c = a + ba * t;
    let r = ra + (rb - ra) * t;
    (p - c).length() - r
}

fn smin_f32(a: f32, b: f32, k: f32) -> f32 {
    if k < 0.01 {
        return a.min(b);
    }
    let h = (k - (a - b).abs()).max(0.0) / k;
    a.min(b) - h * h * k * 0.25
}

fn biped_head_sdf(q: V3, cheek: f32) -> f32 {
    let d_cheek = sd_capsule(q, v3(-0.5, cheek, -2.0), v3(-0.5, -cheek, -2.0), 15.8, 15.8);
    let d_crown = sd_capsule(q, v3(-1.5, 0.0, 1.5), v3(1.0, 0.0, -1.5), 16.5, 16.0);
    smin_f32(d_cheek, d_crown, 5.5)
}

/// 沿头部局部射线 `origin + dir * t` 二分求取与雪球头外表面保持 `clearance` 净距的精确坐标（单位为 `hs`）。
fn biped_head_surface(origin: V3, dir: V3, cheek: f32, clearance: f32) -> V3 {
    let d = dir.unit();
    let (mut lo, mut hi) = (8.0f32, 28.0f32);
    for _ in 0..14 {
        let mid = 0.5 * (lo + hi);
        if biped_head_sdf(origin + d * mid, cheek) < clearance {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    origin + d * (0.5 * (lo + hi))
}

/// 身上的服装和选定的颜色，按部位顺序排列。
#[derive(Clone, Debug, Default)]
pub(super) struct Dressed(pub(super) Vec<(Slot, Vec<Shape>, [Rgb; 2], bool)>);

impl Dressed {
    pub fn new(on: &[(&Garment, [Rgb; 2])]) -> Self {
        Dressed(on.iter().map(|(g, colors)| (g.slot, g.shapes.clone(), *colors, g.hides_ears)).collect())
    }
    pub fn has(&self, slot: Slot) -> bool {
        self.0.iter().any(|(s, _, _, _)| *s == slot)
    }
    pub fn hides_ears(&self) -> bool {
        self.0.iter().any(|(_, _, _, hides)| *hides)
    }
    pub fn cloak_params(&self) -> Option<([f32; 3], [f32; 3], [f32; 2], f32, f32)> {
        for (slot, shapes, _, _) in &self.0 {
            if *slot != Slot::Back {
                continue;
            }
            for s in shapes {
                if let Shape::Drape { anchor: DrapeAnchor::Cloak, top, bot, radii, aspect, sway, .. } = *s {
                    return Some((top, bot, radii, aspect, sway));
                }
            }
        }
        None
    }
}

struct Mount {
    origin: V3,
    center: V3,
    axes: [V3; 3],
    scale: f32,
    thick: f32,
    ring: f32,
    from_left: bool,
    /// 用于眼镜：镜片沿圆头表面弧形包裹（f_wrap），刚性平移至眼心不拉扯爱心瓣；背向镜头一侧平滑收入头内防穿出头廓。
    lens_l_shift: f32,
    temple_l_back: f32,
    f_wrap: f32,
    eye_sep: f32,
    occlude_back: bool,
    apply_waddle: bool,
}

impl Mount {
    fn offset(&self, [f, l, u]: [f32; 3], scale: f32) -> V3 {
        (self.axes[0] * f + self.axes[1] * l + self.axes[2] * u) * scale
    }
    fn at(&self, [f, l, u]: [f32; 3]) -> V3 {
        let mut f = f;
        let mut l = l;
        let mut u = u;
        if self.lens_l_shift.abs() > 1e-4 || self.temple_l_back > 0.0 {
            if f < 10.0 {
                // 镜腿后端贴合圆脸颊外侧、收拢至耳位（f=0）并微降高度：正面平顺不翘浅 V，正侧面保持接近水平
                f = 0.0;
                l = l.signum() * self.temple_l_back;
                u -= 0.4;
            } else {
                if l.abs() > 0.5 {
                    // 镜片与鼻梁端点同步外移至宽眼距位置，既保持爱心瓣间距不变，也让鼻梁与左右镜框自然相连不断开
                    l += l.signum() * self.lens_l_shift;
                }
                // 随横向距离沿圆球面自然向后弯曲，既不让镜桥/上缘埋进额头，也不让外缘在正侧/背面翘出头廓
                f -= self.f_wrap * l * l;
            }
        }
        self.origin + self.offset([f, l, u], self.scale)
    }
}

impl Rig<'_> {
    pub fn dress(&mut self, worn: &Dressed, spec: &BipedSpec, pelvis_r: f32, chest_r: f32, time: f32) -> DressedOut {
        let mut out = DressedOut::default();
        for (slot, shapes, colors, hides_ears) in &worn.0 {
            let is_glasses = *slot == Slot::Eyes
                && shapes
                    .iter()
                    .any(|s| matches!(s, Shape::Ring { .. } | Shape::Capsule { mirror: true, .. }));
            let is_apron = *slot == Slot::Back
                && shapes.iter().any(|s| matches!(s, Shape::Coat { mode: CoatMode::Apron, .. }));
            if *slot == Slot::Eyes && !is_glasses {
                // 海盗眼罩：贴合两足宽眼距雪球头，精确覆盖右眼（睁眼/闭眼/开心/晕倒全遮挡），
                // 并沿头表面生成绕过额头、双侧与脑后的连续绑带（12 个图元，远低于 Slot::Eyes 预算 17）。
                self.dress_eyepatch(spec, colors);
            } else {
                for m in self.mounts(*slot, *hides_ears, is_apron, spec, pelvis_r, chest_r) {
                    for s in shapes {
                        self.shape(&m, s, colors, *slot == Slot::Back, time);
                    }
                }
            }
            let has_cuff =
                *slot == Slot::Body && shapes.iter().any(|s| matches!(s, Shape::Paint { on: Limb::Forearm, .. }));
            for s in shapes {
                match *s {
                    Shape::Paint { on, from, to, stripes, color } => {
                        // 两足角色的鞋只穿在两只脚上，绝不把雨靴/女仆小皮鞋的前腿染色涂到翅膀上！
                        if *slot == Slot::Feet && matches!(on, Limb::UpperArm | Limb::Forearm) {
                            continue;
                        }
                        let layer = if *slot == Slot::Feet { 7 } else { 0 };
                        match on {
                            Limb::Torso => {
                                let to = if from == 0.0 && to <= 0.65 { 0.72 } else { to };
                                out.paint[Part::Body as usize + layer] = Paint {
                                    color: rgb(colors[color], 1.0),
                                    stripe: rgb(colors[1], stripes),
                                    range: [from, to, 0.0, 0.0],
                                };
                            }
                            Limb::Neck => {
                                // 毛衣（color != 0 为米色领口）在两足背面只露窄边，改为衣身主色并上延贴齐头部；
                                // 条纹衫（color == 0）保持原短领范围，不外延覆盖胸口条纹。
                                let (c, to) = if *slot == Slot::Body && color != 0 {
                                    (colors[0], to.max(0.75))
                                } else {
                                    (colors[color], to)
                                };
                                out.paint[Part::Neck as usize + layer] = Paint {
                                    color: rgb(c, 1.0),
                                    stripe: rgb(colors[1], stripes),
                                    range: [from, to, 0.0, 0.0],
                                };
                            }
                            Limb::UpperArm => {
                                // 短袖方案：仅盖住翅根段（Foreleg），绝不延伸到 mid 关节与翅尖（Forelow），彻底消除断袖与飞块
                                let to = if has_cuff { 0.44 } else { 0.56 };
                                out.paint[Part::Foreleg as usize] = Paint {
                                    color: rgb(colors[color], 1.0),
                                    stripe: rgb(colors[1], stripes),
                                    range: [0.0, to, 0.0, 0.0],
                                };
                            }
                            Limb::Forearm => {
                                // 整只翅膀只保留一圈袖口收边，紧贴短袖外缘画在 Foreleg 第二染色层；Forelow 翅尖全露羽毛
                                if *slot == Slot::Body {
                                    out.paint[Part::Foreleg as usize + 7] = Paint {
                                        color: rgb(colors[color], 1.0),
                                        stripe: rgb(colors[1], stripes),
                                        range: [0.42, 0.62, 0.0, 0.0],
                                    };
                                }
                            }
                            Limb::Thigh => {
                                out.paint[Part::Hindleg as usize + layer] = Paint {
                                    color: rgb(colors[color], 1.0),
                                    stripe: rgb(colors[1], stripes),
                                    range: [from, to, 0.0, 0.0],
                                };
                            }
                            Limb::Shin => {
                                out.paint[Part::Hindlow as usize + layer] = Paint {
                                    color: rgb(colors[color], 1.0),
                                    stripe: rgb(colors[1], stripes),
                                    range: [from, to, 0.0, 0.0],
                                };
                            }
                        }
                    }
                    Shape::Hood { face_center, face_size, min_front, trim_width, color } => {
                        // 两足角色眼距更宽（eye_sep=0.58）且嘴部靠前，适度放宽脸口横径让眼睛与扁嘴完整露出不裁切
                        let rx = (face_size[0] + (spec.eye_sep - 0.43).max(0.0) * 0.72).clamp(0.70, 0.96);
                        let ry = face_size[1].max(0.76);
                        out.hood = HoodPaint {
                            color: rgb(colors[color], 1.0),
                            trim: rgb(colors[1 - color], trim_width),
                            open: [face_center[0], face_center[1] + 0.02, rx, ry],
                            extra: [min_front.min(0.42), 0.0, 0.0, 0.0],
                        };
                    }
                    Shape::Coat { mode, from, to, up_range, trim_width, color } => {
                        let idx = if *slot == Slot::Back { 1 } else { 0 };
                        let mode_w = match mode {
                            CoatMode::Tunic => 1.0,
                            CoatMode::Apron => 2.0,
                        };
                        out.coat[idx] = CoatPaint {
                            color: rgb(colors[color], mode_w),
                            trim: rgb(colors[1 - color], trim_width),
                            range: [from, to, up_range[0], up_range[1]],
                        };
                    }
                    Shape::Drape {
                        anchor,
                        top,
                        bot,
                        radii,
                        aspect,
                        open,
                        pleats,
                        scallop,
                        trim_width,
                        collar_close,
                        collar_trim,
                        clasp_size,
                        sway,
                        color,
                    } => {
                        let idx = if *slot == Slot::Back { 1 } else { 0 };
                        out.drapes[idx] = self.build_drape(
                            anchor,
                            top,
                            bot,
                            radii,
                            aspect,
                            open,
                            pleats,
                            scallop,
                            trim_width,
                            collar_close,
                            collar_trim,
                            clasp_size,
                            sway,
                            colors,
                            color,
                            spec,
                            pelvis_r,
                            chest_r,
                            time,
                        );
                    }
                    Shape::Capsule { .. } | Shape::Ring { .. } => {}
                }
            }
        }
        out
    }

    /// 计算两足披风的精确圆台包络：领口后高前低自然斜扣在颈肩处，
    /// 背面严格高于臀背与胸肩最高点（跑、坐、睡、拖起、进食、伸懒腰、打滚均不露白身），
    /// 前襟自然落于下巴与扁嘴下方；同时保持世界倾角 < 21°，八个朝向顶盖始终完整绘制。
    pub(super) fn compute_cloak_hull(
        &self,
        top: [f32; 3],
        bot: [f32; 3],
        radii: [f32; 2],
        aspect: f32,
        sway: f32,
        spec: &BipedSpec,
        pelvis_r: f32,
        chest_r: f32,
        time: f32,
    ) -> CloakHull {
        let pose = self.pose;
        let chub = spec.chub;
        let sway_y = sin(time * 2.4) * sway;
        // 领口平面在身体局部坐标系中略微前倾（后高前低），并与 body_pitch 叠加后不超过 0.36 rad（20.6° < 25° 俯角）
        let tilt = 0.22_f32.min((0.36 - pose.body_pitch).max(0.06));
        let (st, ct) = (sin(tilt), cos(tilt));
        let fwd_local = v3(ct, 0.0, -st);
        let left_local = v3(0.0, 1.0, 0.0);
        let n_local = v3(st, 0.0, ct);

        let neck_base = V3::mix(pose.pelvis, pose.chest, 0.44);
        let top_x = neck_base.x + 0.6;
        let top_y = neck_base.y + top[1] * chub;
        let d_pelvis = dot3(pose.pelvis, n_local) + pelvis_r + 2.8;
        let d_chest = dot3(pose.chest, n_local) + chest_r - 1.4;
        let d_req = d_pelvis.max(d_chest);
        let top_z = (d_req - top_x * n_local.x) / n_local.z.max(0.5);
        let top_w = v3(top_x, top_y, top_z);

        let tuck_k = 1.0 - 0.35 * pose.tuck;
        let mut bot_w = v3(
            pose.pelvis.x - 6.0 + bot[0] * 0.36 * chub * tuck_k,
            pose.pelvis.y + bot[1] * chub + sway_y,
            pose.pelvis.z + bot[2] * 0.86 * chub * tuck_k,
        );
        if !self.rolling {
            bot_w.z = bot_w.z.max(6.0);
        }
        if top_w.z - bot_w.z < 12.0 {
            bot_w.z = top_w.z - 12.0;
        }
        // 睡姿转头埋嘴时沿 wing_pillow 弹簧平滑微扩领口侧径（大嘴体型略加余量），确保藏入披风内的嘴尖绝不从侧边漏出橙点
        let big_bill = spec.bill.as_ref().map_or(0.0, |b| (b.length - 20.6).max(0.0) * 1.4);
        let sleep_pad = (3.0 + big_bill) * pose.wing_pillow.abs();
        let r_top = (radii[0] * 1.18 * chub).max(chest_r * 1.15).max(pelvis_r * 0.92) + sleep_pad;
        let r_bot = (radii[1] * 1.24 * chub).max(pelvis_r * 1.44);
        let eff_aspect = (aspect * 0.85).clamp(1.14, 1.26);
        CloakHull { top_w, bot_w, fwd_local, left_local, n_local, r_top, r_bot, aspect: eff_aspect }
    }

    /// 海盗眼罩：在两足头部局部坐标里直接按精确眼心与头表面 SDF 生成眼罩本体与绕脑后完整连续绑带。
    fn dress_eyepatch(&mut self, spec: &BipedSpec, colors: &[Rgb; 2]) {
        let cheek = 4.6 * spec.head_width;
        let l_unit = spec.eye_sep.clamp(0.35, 0.65);
        let u_unit = 0.03;
        let f_unit = (1.0 - l_unit * l_unit - u_unit * u_unit).max(0.05).sqrt();
        let (ec_s, ec_c) = (sin(EYE_PITCH_COMP), cos(EYE_PITCH_COMP));
        // 眼球投影基 [e_f, e_l, e_u]（在头局部 [f, l, u] 下的单位正交基）
        let e_f = v3(ec_c, 0.0, ec_s);
        let e_l = v3(0.0, 1.0, 0.0);
        let e_u = v3(-ec_s, 0.0, ec_c);
        let eye_dir = (e_f * f_unit - e_l * l_unit + e_u * u_unit).unit();
        let tan_u = (e_u - eye_dir * dot3(e_u, eye_dir)).unit();
        let tan_l = V3::cross(tan_u, eye_dir).unit();
        let eye_origin = v3(-2.6, 0.0, 0.6);

        let (head, f, l, u, hs) = (self.pose.head, self.f, self.l, self.u, self.hs);
        let to_world = |q: V3| head + (f * q.x + l * q.y + u * q.z) * hs;
        let eye_surf = |dir: V3, clearance: f32| to_world(biped_head_surface(eye_origin, dir, cheek, clearance));

        // 1. 眼罩主体（2 颗胶囊组成圆润微尖的经典海盗眼罩）：贴合头表面微微内嵌，
        //    既完全覆盖右眼睁眼/闭眼/开心/晕倒弧线，又避免在对侧正侧/背面显得厚重凸出
        let patch_e = Extra { color: colors[0], ..UP };
        let r_scale = spec.head * (spec.eyes.size / 0.80).clamp(0.92, 1.15);
        let p_in = eye_surf((eye_dir + tan_l * 0.14 + tan_u * 0.04).unit(), -0.85);
        let p_out = eye_surf((eye_dir - tan_l * 0.16 + tan_u * 0.03).unit(), -0.85);
        self.add_with((p_in, 4.75 * r_scale), (p_out, 4.70 * r_scale), Part::Cloth, 0.0, patch_e, true);
        let p_top = eye_surf((eye_dir + tan_u * 0.06).unit(), -0.75);
        let p_bot = eye_surf((eye_dir - tan_u * 0.16).unit(), -0.75);
        self.add_with((p_top, 4.75 * r_scale), (p_bot, 3.65 * r_scale), Part::Cloth, 0.0, patch_e, true);

        // 2. 连续皮质绑带（10 段首尾严格相连的胶囊）：从眼罩外侧绕右侧、脑后、左侧再斜跨额头回到眼罩内上缘
        let strap_e = Extra { color: colors[1], ..UP };
        let strap_r = 1.32 * spec.head;
        let head_surf_deg = |az_deg: f32, el_deg: f32| {
            let az = az_deg.to_radians();
            let el = el_deg.to_radians();
            let dir = v3(cos(el) * cos(az), cos(el) * sin(az), sin(el));
            to_world(biped_head_surface(v3(0.0, 0.0, 0.0), dir, cheek, 0.72))
        };
        let p_start = eye_surf((eye_dir - tan_l * 0.22 + tan_u * 0.05).unit(), 0.45);
        let p_end = eye_surf((eye_dir + tan_l * 0.16 + tan_u * 0.16).unit(), 0.45);
        let pts = [
            p_start,
            head_surf_deg(-66.0, 21.0),
            head_surf_deg(-98.0, 22.0),
            head_surf_deg(-136.0, 23.0),
            head_surf_deg(180.0, 24.0),
            head_surf_deg(136.0, 24.0),
            head_surf_deg(96.0, 26.0),
            head_surf_deg(56.0, 35.0),
            head_surf_deg(22.0, 39.0),
            head_surf_deg(-8.0, 32.0),
            p_end,
        ];
        for pair in pts.windows(2) {
            self.add_with((pair[0], strap_r), (pair[1], strap_r), Part::Trim, 0.0, strap_e, true);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn build_drape(
        &self,
        anchor: DrapeAnchor,
        top: [f32; 3],
        bot: [f32; 3],
        radii: [f32; 2],
        aspect: f32,
        open: f32,
        pleats: f32,
        scallop: f32,
        trim_width: f32,
        collar_close: f32,
        collar_trim: f32,
        clasp_size: f32,
        sway: f32,
        colors: &[Rgb; 2],
        color: usize,
        spec: &BipedSpec,
        pelvis_r: f32,
        chest_r: f32,
        time: f32,
    ) -> Drape {
        let pose = self.pose;
        let chub = spec.chub;
        let sway_y = sin(time * 2.4) * sway;
        let (top_w, mut bot_w, r_top, r_bot, eff_aspect, fwd_local, left_local) = match anchor {
            DrapeAnchor::Skirt => {
                // 两足圆梨形胖肚子（pelvis_r ~ 24.9）：裙腰贴合胸腹交界、裙摆外张包住圆肚且高于橙色鸭脚；
                // 后开前半围裙（open < -0.01）半径略大于连衣裙摆，保证叠穿在衣服外面不穿模。
                let is_apron = open < -0.01;
                let waist = V3::mix(pose.pelvis, pose.chest, if is_apron { 0.44 } else { 0.36 });
                let top_w = v3(
                    waist.x + top[0] * 0.45 * chub + if is_apron { 2.0 } else { 0.0 },
                    waist.y + top[1] * chub,
                    waist.z + top[2] * 0.38 * chub,
                );
                let bot_w = v3(
                    pose.pelvis.x + bot[0] * 0.45 * chub + if is_apron { 2.8 } else { 0.4 },
                    pose.pelvis.y + bot[1] * chub + sway_y,
                    pose.pelvis.z + bot[2] * 0.88 * chub,
                );
                let boost = if is_apron { 1.38 } else { 1.24 };
                let r_top = (radii[0] * boost * chub).max(chest_r * if is_apron { 1.10 } else { 1.04 });
                let r_bot = (radii[1] * (if is_apron { 1.28 } else { 1.14 }) * chub)
                    .max(pelvis_r * if is_apron { 1.12 } else { 1.06 });
                (
                    top_w,
                    bot_w,
                    r_top,
                    r_bot,
                    (aspect * 0.82).clamp(1.0, 1.18),
                    v3(1.0, 0.0, 0.0),
                    v3(0.0, 1.0, 0.0),
                )
            }
            DrapeAnchor::Cloak => {
                let hull = self.compute_cloak_hull(top, bot, radii, aspect, sway, spec, pelvis_r, chest_r, time);
                (hull.top_w, hull.bot_w, hull.r_top, hull.r_bot, hull.aspect, hull.fwd_local, hull.left_local)
            }
        };
        if !self.rolling {
            let floor_z = if matches!(anchor, DrapeAnchor::Cloak) { 6.0 } else { 9.5 };
            bot_w.z = bot_w.z.max(floor_z);
        }
        if top_w.z - bot_w.z < 10.0 {
            bot_w.z = top_w.z - 10.0;
        }
        let tp = self.project_pt(top_w, true);
        let bp = self.project_pt(bot_w, true);
        let gt = self.project_ground(top_w, true);
        let gb = self.project_ground(bot_w, true);
        let fwd = self.view_dir(fwd_local, true);
        let left = self.view_dir(left_local, true);
        Drape {
            top: tp.with(r_top),
            bot: bp.with(r_bot),
            fwd: fwd.with(eff_aspect),
            left: left.with(open),
            color: rgb(colors[color], pleats),
            trim: rgb(colors[1 - color], trim_width),
            style: [scallop, collar_close, collar_trim, clasp_size],
            sh: [gt.x, gt.y, gb.x, gb.y],
        }
    }

    fn mounts(
        &self,
        slot: Slot,
        hides_ears: bool,
        is_apron: bool,
        spec: &BipedSpec,
        pelvis_r: f32,
        chest_r: f32,
    ) -> Vec<Mount> {
        let pose = self.pose;
        let left = v3(0.0, 1.0, 0.0);
        match slot {
            Slot::Head if hides_ears => {
                // 动物头套 / 少女头巾 / 骑士头盔：贴合两足雪球头与圆脸颊，耳朵/鱼鳍/羽饰不埋头
                let hw = (spec.head_width - 1.0).max(0.0);
                let origin = pose.head + self.u * (-0.4 * self.hs);
                vec![Mount {
                    origin,
                    center: origin,
                    axes: [self.f, self.l * (1.0 + 0.65 * hw), self.u],
                    scale: self.hs * 1.02,
                    thick: spec.head * 1.02,
                    ring: self.hs * 1.02,
                    from_left: true,
                    lens_l_shift: 0.0,
                    temple_l_back: 0.0,
                    f_wrap: 0.0,
                    eye_sep: 0.58,
                    occlude_back: false,
                    apply_waddle: true,
                }]
            }
            Slot::Head => {
                // 圆润无耳头顶：帽檐贴合头顶圆弧，高礼帽/巫师帽也在 240×220 画布内
                let shift = self.u * (-1.0 * self.hs) + self.f * (-0.4 * self.hs);
                vec![Mount {
                    origin: pose.head + shift,
                    center: pose.head + shift,
                    axes: [self.f, self.l, self.u],
                    scale: self.hs * 0.96,
                    thick: spec.head * 0.98,
                    ring: self.hs * 0.96,
                    from_left: true,
                    lens_l_shift: 0.0,
                    temple_l_back: 0.0,
                    f_wrap: 0.0,
                    eye_sep: 0.58,
                    occlude_back: false,
                    apply_waddle: true,
                }]
            }
            Slot::Eyes => {
                // 使用真实头部水平正交基 [f, l, u] 并沿圆头球面弧形包裹（f_wrap），
                // 对齐恢复后的已确认眼位（eye_center = (-2.6, 0, 0.6), R = 18.0, eye_sep = 0.58）；
                // 背向镜头的一侧镜片平滑收入头内由头部自然遮挡，正侧/背斜侧/背面绝不翘出头顶或头廓。
                let l_unit = spec.eye_sep.clamp(0.35, 0.65);
                let u_unit = 0.03;
                let f_unit = (1.0 - l_unit * l_unit - u_unit * u_unit).max(0.05).sqrt();
                let (ec_s, ec_c) = (sin(EYE_PITCH_COMP), cos(EYE_PITCH_COMP));
                let eye_l = EYE_SPHERE_R * l_unit;
                let eye_u = 0.6 + EYE_SPHERE_R * (f_unit * ec_s + u_unit * ec_c);
                let cheek = 4.6 * spec.head_width;

                let scale_factor = 0.84;
                let f_wrap = 0.015;
                let l_eye_json = eye_l / scale_factor;
                let f_eye_front = 13.8;
                let origin = pose.head
                    + self.f * ((f_eye_front - (18.0 - f_wrap * l_eye_json * l_eye_json) * scale_factor) * self.hs)
                    + self.u * ((eye_u - 0.35 - 0.6 * scale_factor) * self.hs);
                let lens_l_shift = l_eye_json - 8.2;
                let temple_l_back = (cheek + 14.1) / scale_factor;
                vec![Mount {
                    origin,
                    center: origin,
                    axes: [self.f, self.l, self.u],
                    scale: self.hs * scale_factor,
                    thick: spec.head * 1.08,
                    ring: self.hs * 0.77,
                    from_left: true,
                    lens_l_shift,
                    temple_l_back,
                    f_wrap,
                    eye_sep: l_unit,
                    occlude_back: true,
                    apply_waddle: true,
                }]
            }
            Slot::Ears => {
                // 头戴式/入耳式耳机与毛绒耳包贴合圆脸颊两侧，头梁紧贴圆头顶外侧不悬空也不埋头
                let hw = 1.0 + (spec.head_width - 1.0) * 0.5;
                let origin = pose.head + self.f * (-1.0 * self.hs) + self.u * (-1.1 * self.hs);
                vec![Mount {
                    origin,
                    center: origin,
                    axes: [self.f, self.l * hw, self.u],
                    scale: self.hs * 1.01,
                    thick: spec.head,
                    ring: self.hs * 1.01,
                    from_left: true,
                    lens_l_shift: 0.0,
                    temple_l_back: 0.0,
                    f_wrap: 0.0,
                    eye_sep: 0.58,
                    occlude_back: false,
                    apply_waddle: true,
                }]
            }
            Slot::Neck => {
                // 挂在清晰收窄的短脖子上，围巾/领结/项圈贴合在短嘴下方；
                // 低头进食时脖子前伸变平，适当外扩环径防胸腔和头球吞没围巾/领结/项圈，且嘴仍不穿过。
                let up = (pose.head - pose.chest).unit();
                let front = (v3(up.z, 0.0, -up.x) + v3(0.001, 0.0, 0.0)).unit();
                let bend = smooth((up.x - 0.15) / 0.65);
                let center = V3::mix(pose.chest, pose.head, 0.46 + 0.06 * bend);
                let r = (13.6 + 4.4 * bend) * spec.chub.max(self.hs * 0.96);
                vec![Mount {
                    origin: center + front * r,
                    center,
                    axes: [front, left, up],
                    scale: 1.0,
                    thick: 1.0,
                    ring: r,
                    from_left: false,
                    lens_l_shift: 0.0,
                    temple_l_back: 0.0,
                    f_wrap: 0.0,
                    eye_sep: 0.58,
                    occlude_back: false,
                    apply_waddle: true,
                }]
            }
            Slot::Body => {
                let front = (pose.chest - pose.pelvis).unit();
                let up = V3::cross(front, left).unit();
                let origin = V3::mix(pose.pelvis, pose.chest, 0.52) + up * ((pelvis_r + chest_r) * 0.5);
                vec![Mount {
                    origin,
                    center: origin,
                    axes: [front, left, up],
                    scale: spec.chub,
                    thick: spec.chub,
                    ring: spec.chub,
                    from_left: false,
                    lens_l_shift: 0.0,
                    temple_l_back: 0.0,
                    f_wrap: 0.0,
                    eye_sep: 0.58,
                    occlude_back: false,
                    apply_waddle: true,
                }]
            }
            Slot::Back if is_apron => {
                // 围裙背后的大蝴蝶结挂在腰际正后方（贴合围裙腰带），不飘到肩背上方
                let front = (pose.chest - pose.pelvis).unit();
                let up = V3::cross(front, left).unit();
                let origin =
                    V3::mix(pose.pelvis, pose.chest, 0.24) + up * (pelvis_r * 0.86) + front * (-6.8);
                vec![Mount {
                    origin,
                    center: origin,
                    axes: [front, left * 1.05, up],
                    scale: spec.chub,
                    thick: spec.chub,
                    ring: spec.chub,
                    from_left: false,
                    lens_l_shift: 0.0,
                    temple_l_back: 0.0,
                    f_wrap: 0.0,
                    eye_sep: 0.58,
                    occlude_back: false,
                    apply_waddle: true,
                }]
            }
            Slot::Back => {
                // 背饰（披风/小背包）沿圆背轮廓向后上抬出，保证披风完整垂落不穿模
                let front = (pose.chest - pose.pelvis).unit();
                let up = V3::cross(front, left).unit();
                let origin =
                    V3::mix(pose.pelvis, pose.chest, 0.58) + up * ((pelvis_r + chest_r) * 0.54) + front * (-1.5);
                vec![Mount {
                    origin,
                    center: origin,
                    axes: [front, left * 1.12, up],
                    scale: spec.chub * 1.06,
                    thick: spec.chub * 1.08,
                    ring: spec.chub * 1.06,
                    from_left: false,
                    lens_l_shift: 0.0,
                    temple_l_back: 0.0,
                    f_wrap: 0.0,
                    eye_sep: 0.58,
                    occlude_back: false,
                    apply_waddle: true,
                }]
            }
            // 方案 A：两只脚都能穿鞋，鞋挂在左右脚掌上并随脚掌角度微倾
            Slot::Feet => [(pose.foot_l, pose.foot_l_pitch), (pose.foot_r, pose.foot_r_pitch)]
                .map(|(foot, pitch)| {
                    let (sp, cp) = (sin(pitch), cos(pitch));
                    let fwd = v3(cp, 0.0, -sp);
                    let up = v3(sp, 0.0, cp);
                    let origin = foot + v3(0.8, 0.0, 1.4);
                    Mount {
                        origin,
                        center: origin,
                        axes: [fwd, left, up],
                        scale: 1.04,
                        thick: 1.04,
                        ring: 1.04,
                        from_left: false,
                        lens_l_shift: 0.0,
                        temple_l_back: 0.0,
                        f_wrap: 0.0,
                        eye_sep: 0.58,
                        occlude_back: false,
                        apply_waddle: false,
                    }
                })
                .into(),
        }
    }

    /// 按左右镜片各自对应眼球的朝向平滑决定遮挡：
    /// 只要该侧眼球仍可见（eye_facing >= -0.26，覆盖朝向 0..0.9 整个区间），该侧镜片与镜腿就保持完整可见；
    /// 居中鼻梁（side == 0）随正脸转向正侧面时平滑收拢，避免一端收拢一端外露拉出斜角；
    /// 一旦该侧眼球转入头后（正侧远侧眼 -0.525、背面双眼 -0.734），平滑收入头球内，正侧与背面零冒头。
    fn tuck_backfacing(&self, p: V3, r: f32, m: &Mount, side: f32) -> (V3, f32) {
        if !m.occlude_back {
            return (p, r);
        }
        let head_c = self.pose.head + self.u * (-0.5 * self.hs);
        let rel = p - head_c;
        let len = rel.length();
        if len < 1e-3 {
            return (p, r);
        }
        let dir = rel * (1.0 / len);
        let hide = if side.abs() < 0.1 {
            let face_facing = self.view_dir(self.f, m.apply_waddle).z;
            smooth((0.36 - face_facing) / 0.14)
        } else {
            let sep = m.eye_sep;
            let fwd = (1.0 - sep * sep).max(0.05).sqrt();
            let eye_dir = (self.f * fwd + self.l * (side * sep)).unit();
            let eye_facing = self.view_dir(eye_dir, m.apply_waddle).z;
            smooth((-0.14 - eye_facing) / 0.12)
        };
        if hide <= 1e-4 {
            return (p, r);
        }
        let tucked = V3::mix(p, head_c + dir * (len * 0.35), hide);
        (tucked, r * (1.0 - 0.65 * hide))
    }

    fn shape(&mut self, m: &Mount, s: &Shape, colors: &[Rgb; 2], trails: bool, time: f32) {
        let look =
            |color: usize| (if color == 0 { Part::Cloth } else { Part::Trim }, Extra { color: colors[color], ..UP });
        let sides = |mirror: bool| if mirror { &[1.0f32, -1.0][..] } else { &[1.0][..] };
        match *s {
            Shape::Capsule { from, to, radii, sway, blend, mirror, color, fixed_color } => {
                let (part, e) = match fixed_color {
                    Some(rgb) => (Part::Trim, Extra { color: rgb, ..UP }),
                    None => look(color),
                };
                let wave = sin(time * 2.0);
                for side in sides(mirror) {
                    let end = |[f, l, u]: [f32; 3], sway: f32, r: f32| {
                        let r = r * m.thick;
                        let eye_side = if mirror { *side } else { 0.0 };
                        let mut p = m.at([f, l * side + sway * wave, u]);
                        if trails && !self.rolling {
                            p.z = p.z.max(r * 0.65 + 1.5);
                        }
                        self.tuck_backfacing(p, r, m, eye_side)
                    };
                    let (a, b) = (end(from, sway[0], radii[0]), end(to, sway[1], radii[1]));
                    self.add_with(a, b, part, blend, e, m.apply_waddle);
                }
            }
            Shape::Ring { at: [f, l, u], size, thickness, segments, facing, blend, mirror, color } => {
                let (part, e) = look(color);
                let r = thickness * m.thick;
                for side in sides(mirror) {
                    let l_raw = l * side;
                    let l_center = if l_raw.abs() > 3.5 { l_raw + l_raw.signum() * m.lens_l_shift } else { l_raw };
                    let point = |i: usize| {
                        let a = i as f32 / segments as f32 * 2.0 * PI;
                        let (x, y) = if m.from_left { (-sin(a), cos(a)) } else { (cos(a), sin(a)) };
                        let (x, y) = (x * size[0], y * size[1]);
                        let ring = match facing {
                            Facing::Up => [x, y, 0.0],
                            Facing::Front => [0.0, y, x],
                        };
                        let l_pt = l_center + ring[1] * (m.ring / m.scale.max(1e-4));
                        let f_pt = f - m.f_wrap * l_pt * l_pt;
                        m.center + m.offset([f_pt, l_center, u], m.scale) + m.offset(ring, m.ring)
                    };
                    for i in 0..segments {
                        let a = self.tuck_backfacing(point(i), r, m, *side);
                        let b = self.tuck_backfacing(point(i + 1), r, m, *side);
                        self.add_with(a, b, part, blend, e, m.apply_waddle);
                    }
                }
            }
            Shape::Paint { .. } | Shape::Hood { .. } | Shape::Coat { .. } | Shape::Drape { .. } => {}
        }
    }
}
