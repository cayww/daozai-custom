//! D3D11 定制皮肤的动态绘制：星雨（夜空星点）、深海（蓝色波纹）与极光（流动光带）。
//! 星雨/深海不依赖 HLSL 玻璃 pass，直接由 egui 在岛体形状内叠加绘制；
//! 极光走顶点着色网格（和悬浮云同一路数），逐顶点采样颜色、由岛体轮廓天然裁住。
//! 所有动画只用传入的时间 `t`，无自身状态，展开/收起/停靠都能即时跟随。

use eframe::egui::{self, Color32, Pos2, Rect, Shape};

/// 星雨：在形状内撒一层固定分布的星点，按时间缓慢闪烁。
/// 星星位置由 `idx` 的确定性 hash 决定（不用随机源，避免逐帧抖动）。
pub fn star_rain(painter: &egui::Painter, rect: Rect, t: f64, scale: f32) {
    let w = rect.width();
    let h = rect.height();
    if w < 8.0 || h < 8.0 {
        return;
    }
    // 密度随面积走，但限制上限，收起态小胶囊也有几颗。
    let count = ((w * h) / 240.0).round().clamp(6.0, 90.0) as usize;
    for i in 0..count {
        let fx = fract((i as f32 + 1.0) * 0.61803398875);
        let fy = fract((i as f32 + 1.0) * 0.41421356237);
        let x = rect.min.x + fx * w;
        let y = rect.min.y + fy * h;
        // 每颗星独立相位与周期，慢闪（2~5 秒一圈）。
        let phase = fract((i as f32 + 1.0) * 0.7548776662) * std::f32::consts::TAU;
        let period = 2.0 + fract((i as f32 + 1.0) * 0.5698402909) * 3.0;
        let k = 0.5 + 0.5 * ((t as f32 / period * std::f32::consts::TAU + phase).sin());
        let size = (0.6 + 1.5 * fract((i as f32 + 1.0) * 0.1234567)) * scale;
        let alpha = (40.0 + 190.0 * k * k).round() as u8;
        let tint = if i % 7 == 0 {
            Color32::from_rgba_unmultiplied(180, 200, 255, alpha)
        } else {
            Color32::from_white_alpha(alpha)
        };
        painter.circle_filled(Pos2::new(x, y), size.max(0.4), tint);
        // 亮星加一圈柔光。
        if k > 0.85 {
            painter.circle_filled(Pos2::new(x, y), size * 2.4, Color32::from_white_alpha(12));
        }
    }
}

/// 深海：几层缓慢横向漂移的波纹高光（正弦带），营造水下光束感。
pub fn deep_sea(painter: &egui::Painter, rect: Rect, t: f64, scale: f32) {
    let w = rect.width();
    let h = rect.height();
    if w < 8.0 || h < 8.0 {
        return;
    }
    let layers = 3;
    for layer in 0..layers {
        let speed = 0.35 + layer as f32 * 0.12;
        let phase = t as f32 * speed + layer as f32 * 1.7;
        // 每条波纹是一条细的亮带，宽度随层变化。
        let band = (h / (layers as f32 + 1.0)) * (layer as f32 + 1.0);
        let y = rect.min.y + band + phase.sin() * (h * 0.12);
        let alpha = (18.0 + 26.0 * (0.5 + 0.5 * phase.cos())) .round().clamp(0.0, 48.0) as u8;
        let pts: Vec<Pos2> = (0..=12)
            .map(|i| {
                let x = rect.min.x + (i as f32 / 12.0) * w;
                let wave = (i as f32 * 0.55 + phase).sin() * (2.5 * scale);
                Pos2::new(x, y + wave)
            })
            .collect();
        painter.add(Shape::line(
            pts,
            egui::Stroke::new((1.0 + layer as f32 * 0.3) * scale, Color32::from_rgba_unmultiplied(120, 190, 240, alpha)),
        ));
    }
    // 顶部一层浅浅的水面光，和深处拉开层次。
    let top = Rect::from_min_max(
        rect.min,
        Pos2::new(rect.max.x, rect.min.y + (h * 0.35).max(4.0)),
    );
    painter.add(Shape::rect_filled(
        top,
        0.0,
        Color32::from_rgba_unmultiplied(90, 170, 235, 22),
    ));
}

/// 星空：确定性星点 + 星座连线 + 周期流星（egui painter 叠加，纯绘制、无抓屏）。
///
/// - 星点位置由索引哈希决定，不随帧抖动；每颗星独立相位慢闪；
/// - 亮星之间用淡蓝色细线连成星座，连线随相位缓慢明灭；
/// - 流星每 7~14 秒一轮，沿斜线掠过岛体，头部亮点 + 渐隐尾迹；
/// - 连线/尾迹都限制在岛体内侧矩形内，避免越过胶囊圆角。
pub fn starfield(painter: &egui::Painter, rect: Rect, t: f64, scale: f32) {
    let w = rect.width();
    let h = rect.height();
    if w < 8.0 || h < 8.0 {
        return;
    }
    let count = ((w * h) / 210.0).round().clamp(14.0, 120.0) as usize;
    let mut bright: Vec<Pos2> = Vec::new();
    let inside = rect.shrink((3.0 * scale).min(6.0));
    for i in 0..count {
        let n = i as f32 + 1.0;
        let x = rect.min.x + fract(n * 0.61803398875) * w;
        let y = rect.min.y + fract(n * 0.41421356237) * h;
        let phase = fract(n * 0.7548776662) * std::f32::consts::TAU;
        let period = 2.5 + fract(n * 0.5698402909) * 4.0;
        let k = 0.5 + 0.5 * ((t as f32 / period * std::f32::consts::TAU + phase).sin());
        let size = (0.55 + 1.35 * fract(n * 0.1234567)) * scale;
        let alpha = (45.0 + 195.0 * k * k).round().clamp(0.0, 255.0) as u8;
        let tint = if fract(n * 0.3183098861) > 0.72 {
            Color32::from_rgba_unmultiplied(190, 212, 255, alpha)
        } else {
            Color32::from_white_alpha(alpha)
        };
        painter.circle_filled(Pos2::new(x, y), size.max(0.4), tint);
        if k > 0.82 {
            painter.circle_filled(Pos2::new(x, y), size * 2.6, Color32::from_white_alpha(10));
        }
        if fract(n * 0.3183098861) > 0.72 && inside.contains(Pos2::new(x, y)) {
            bright.push(Pos2::new(x, y));
        }
    }

    // 星座连线：亮星按空间距离找最近邻相连（不是按索引顺序），每颗星最多两条边、
    // 限制在 30% 面宽内，避免横穿面板的乱线，同时保证能连成星座形状。
    let max_len = w * 0.30;
    let min_len = 12.0 * scale;
    let breathe = 0.5 + 0.5 * (t as f32 * 0.35).sin();
    let mut edges: Vec<(usize, usize, f32)> = Vec::new();
    for i in 0..bright.len() {
        for j in (i + 1)..bright.len() {
            let d = bright[i].distance(bright[j]);
            if d >= min_len && d <= max_len {
                edges.push((i, j, d));
            }
        }
    }
    edges.sort_by(|a, b| a.2.total_cmp(&b.2));
    let mut degree = vec![0u8; bright.len()];
    let max_edges = (bright.len() / 2).clamp(4, 14);
    let mut drawn = 0usize;
    for &(i, j, _) in &edges {
        if drawn >= max_edges {
            break;
        }
        if degree[i] >= 2 || degree[j] >= 2 {
            continue;
        }
        degree[i] += 1;
        degree[j] += 1;
        drawn += 1;
        let alpha = (16.0 + 28.0 * breathe).round() as u8;
        painter.line_segment(
            [bright[i], bright[j]],
            egui::Stroke::new(0.8 * scale, Color32::from_rgba_unmultiplied(150, 190, 255, alpha)),
        );
    }

    // 流星：每颗有独立周期与起点，7~14 秒一轮，掠过时间约 1.1 秒。
    let meteors = if w > 160.0 { 3 } else if w > 80.0 { 2 } else { 1 };
    for m in 0..meteors {
        let period = 7.0 + m as f32 * 3.5;
        let phase = (t as f32 + m as f32 * 2.3).rem_euclid(period);
        if phase > 1.1 {
            continue;
        }
        let u = phase / 1.1;
        let sx = inside.left() + u * inside.width() * 1.35 - inside.width() * 0.18;
        let sy = inside.top() + inside.height() * (0.15 + fract((m as f32 + 1.0) * 0.7548776662) * 0.55);
        let dir = egui::vec2(-26.0 * scale, -11.0 * scale);
        // 尾迹：由远及近逐段变亮，头部一颗白点。
        for seg in 0..6 {
            let f0 = seg as f32 / 6.0;
            let f1 = (seg + 1) as f32 / 6.0;
            let a = Pos2::new(sx + dir.x * f1, sy + dir.y * f1);
            let b = Pos2::new(sx + dir.x * f0, sy + dir.y * f0);
            if !inside.contains(a) && !inside.contains(b) {
                continue;
            }
            let alpha = (10.0 + 120.0 * (1.0 - f0) * (1.0 - u) + 60.0 * (1.0 - f0)).round().clamp(0.0, 200.0) as u8;
            painter.line_segment([a, b], egui::Stroke::new((1.8 - 1.2 * f0) * scale.max(0.5), Color32::from_rgba_unmultiplied(200, 230, 255, alpha)));
        }
        if inside.contains(Pos2::new(sx, sy)) {
            painter.circle_filled(Pos2::new(sx, sy), 1.5 * scale.max(0.5), Color32::from_white_alpha(220));
        }
    }
}

#[inline]
fn fract(v: f32) -> f32 {
    v - v.floor()
}

// ---------------------------------------------------------------------------
// 极光：深夜蓝底 + 横贯全宽的连续弧带（光帘）
// ---------------------------------------------------------------------------

/// 主光带：下缘偏绿，向上过渡到青蓝；副光带：更靠上的紫罗兰。
const AURORA_GREEN: [f32; 3] = [0.14, 0.86, 0.56];
const AURORA_BLUE: [f32; 3] = [0.10, 0.62, 0.86];
const AURORA_VIOLET: [f32; 3] = [0.52, 0.34, 0.92];
/// 光带流动的角速度（弧度/秒）：整条弧带缓慢起伏，光柱沿带面流动，约 8 秒走完一个正弦周期。
const AURORA_FLOW: f32 = 0.55;
/// 光带最亮处的相对亮度上限（线性空间）。白字要 ≥ 4.5:1 需要 ≤ 0.183；
/// 底色半透明，纯白桌面会透上来把亮度再抬一截，所以留足余量取 0.125，
/// 实测「收起 / 展开」在任意位置叠在纯白桌面上仍 ≥ 4.5:1。
const AURORA_MAX_LUMA: f32 = 0.125;

/// 极光底色不透明度：收起时是一条较实的药丸，展开时顶部更实、底部略透。
pub fn aurora_alpha(expand: f32, v: f32) -> f32 {
    let expand = expand.clamp(0.0, 1.0);
    let collapsed = 0.90;
    let top = collapsed + (0.94 - collapsed) * expand;
    let bottom = collapsed + (0.86 - collapsed) * expand;
    top + (bottom - top) * v.clamp(0.0, 1.0).powf(1.25)
}

/// 极光：把一个顶点合成成颜色（未预乘）。`x/y` 是岛体局部坐标，`t` 为当前时间（秒）。
///
/// 参照真实极光的形态（不是散落的光斑，而是**连续的帘幕状弧带**）：
/// - 一条横贯全宽的连续弧带：中心线只做低频缓慢起伏，整条带子不断开；
/// - 弧带下缘清晰明亮（真实极光贴着地磁线形成的亮边），向上拖出很长的柔和光尾；
/// - 带面上有一排排连续的竖向光柱（沿弧带方向排列、相位沿 u 流动），像光帘在轻微摆动；
/// - 颜色自下而上由氧原子的绿过渡到青蓝，更高处叠一条更宽更淡的紫罗兰副带（氮分子/高层氧）；
/// - 亮度上限 + 底色不透明度两道保险，保证白字在任意桌面底色上都可读。
pub fn aurora_compose(x: f32, y: f32, w: f32, h: f32, t: f64, expand: f32) -> Color32 {
    let w = w.max(1.0);
    let h = h.max(1.0);
    let (u, v) = ((x / w).clamp(0.0, 1.0), (y / h).clamp(0.0, 1.0));
    let ph = t as f32 * AURORA_FLOW;

    // 1) 深夜蓝底：顶部略亮，底部沉入墨蓝
    let mut c = [
        0.043 + (0.024 - 0.043) * v,
        0.078 + (0.047 - 0.078) * v,
        0.133 + (0.086 - 0.133) * v,
    ];

    // 2) 主光带：一条横贯全宽的连续弧带，低频起伏（整条带子不断开）
    let y1 = 0.44 + 0.15 * (u * 2.6 + ph + 0.4).sin() + 0.05 * (u * 5.2 - ph * 0.6 + 1.2).sin();
    let d1 = v - y1; // >0 在弧带下方
    let prof1 = if d1 >= 0.0 {
        (-(d1 / 0.065).powi(2)).exp() // 下缘：清晰的亮边
    } else {
        (-(d1 / 0.24).powi(2)).exp() // 上方：柔和的长光尾
    };
    // 竖向光柱：沿弧带方向连续排列的细密光柱，相位沿 u 流动（光帘在轻微摆动）
    let rays1 = 0.70 + 0.30 * (0.60 * (u * 18.0 + ph * 2.4).sin() + 0.40 * (u * 31.0 - ph * 1.9 + 0.8).sin());
    let k1 = prof1 * rays1.max(0.0);
    // 颜色自下而上由绿过渡到青蓝
    let above = (-d1 / 0.24).clamp(0.0, 1.0);
    let col1 = [
        AURORA_GREEN[0] + (AURORA_BLUE[0] - AURORA_GREEN[0]) * above,
        AURORA_GREEN[1] + (AURORA_BLUE[1] - AURORA_GREEN[1]) * above,
        AURORA_GREEN[2] + (AURORA_BLUE[2] - AURORA_GREEN[2]) * above,
    ];
    for i in 0..3 {
        c[i] += col1[i] * k1 * 0.62;
    }

    // 3) 副光带：更靠上的紫罗兰色弧带，更宽更淡，光柱更疏
    let y2 = 0.22 + 0.09 * (u * 2.1 - ph * 0.7 + 2.0).sin() + 0.04 * (u * 4.3 + ph * 0.5 + 0.3).sin();
    let d2 = v - y2;
    let prof2 = if d2 >= 0.0 {
        (-(d2 / 0.10).powi(2)).exp()
    } else {
        (-(d2 / 0.20).powi(2)).exp()
    };
    let rays2 = 0.72 + 0.28 * (0.55 * (u * 15.0 - ph * 1.8 + 1.4).sin() + 0.45 * (u * 27.0 + ph * 1.4).sin());
    let k2 = prof2 * rays2.max(0.0);
    for i in 0..3 {
        c[i] += AURORA_VIOLET[i] * k2 * 0.46;
    }

    // 4) 亮度上限：压掉最亮处，保证白字在任意桌面底色上都可读（保留色相）。
    aurora_cap_luma(&mut c, AURORA_MAX_LUMA);

    let a = aurora_alpha(expand, v);
    let q = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    Color32::from_rgba_unmultiplied(q(c[0]), q(c[1]), q(c[2]), q(a))
}

fn aurora_lin(v: f32) -> f32 {
    let v = v.clamp(0.0, 1.0);
    if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
}

fn aurora_luma(c: [f32; 3]) -> f32 {
    0.2126 * aurora_lin(c[0]) + 0.7152 * aurora_lin(c[1]) + 0.0722 * aurora_lin(c[2])
}

/// 把颜色按比例压到给定相对亮度以下，保留色相。
fn aurora_cap_luma(c: &mut [f32; 3], max_l: f32) {
    let l = aurora_luma(*c);
    if l > max_l {
        // sRGB 是 gamma 空间，按 2.2 次幂折算回线性再缩放。
        let k = (max_l / l).powf(1.0 / 2.2);
        for v in c.iter_mut() {
            *v *= k;
        }
    }
}

// ---------------------------------------------------------------------------
// CRT 终端：绿色荧光屏 + 扫描线 + 缓慢下扫的回扫亮带
// ---------------------------------------------------------------------------

/// 荧光绿主色（sRGB 0..1）。
const CRT_GREEN: [f32; 3] = [0.10, 0.95, 0.42];
/// 回扫亮带每秒走过的屏幕比例（约 6 秒一趟）。
const CRT_SWEEP: f32 = 0.16;

/// CRT 底色不透明度：接近不透明的荧光屏（要沉得住扫描线），展开顶部略实、底部略透。
pub fn crt_alpha(expand: f32, v: f32) -> f32 {
    let expand = expand.clamp(0.0, 1.0);
    let top = 0.95 + (0.965 - 0.95) * expand;
    let bottom = 0.95 + (0.93 - 0.95) * expand;
    top + (bottom - top) * v.clamp(0.0, 1.0).powf(1.2)
}

/// CRT 终端底色：深墨绿荧光底 + 中央荧光余晖 + 自上而下缓慢回扫的亮带 + 轻微闪烁与边角压暗。
/// 扫描线是独立的细线叠加（见 [`crt_scanlines`]），这里只负责平滑的底色与光。
pub fn crt_compose(x: f32, y: f32, w: f32, h: f32, t: f64, expand: f32) -> Color32 {
    let w = w.max(1.0);
    let h = h.max(1.0);
    let (u, v) = ((x / w).clamp(0.0, 1.0), (y / h).clamp(0.0, 1.0));

    // 1) 深墨绿荧光底
    let mut c = [
        0.016 + (0.007 - 0.016) * v,
        0.055 + (0.028 - 0.055) * v,
        0.030 + (0.017 - 0.030) * v,
    ];

    // 2) 中央荧光余晖 + 边角压暗（显像管弧面感）
    let d = ((u - 0.5) * 1.15).powi(2) + ((v - 0.42) * 1.05).powi(2);
    let glow = (-d * 2.2).exp();
    for i in 0..3 {
        c[i] += CRT_GREEN[i] * glow * 0.085;
    }
    let vig = 1.0 - 0.30 * ((u - 0.5).abs() * 2.0).powf(3.0);
    for i in 0..3 {
        c[i] *= vig;
    }

    // 3) 回扫亮带：一条柔和的亮带自上而下缓慢扫过
    let sweep = ((t as f32 * CRT_SWEEP).fract() * 1.3) - 0.15;
    let band = (-((v - sweep) / 0.06).powi(2)).exp();
    // 4) 荧光屏轻微闪烁（±1.5%，不刺眼）
    let flicker = 1.0 + 0.015 * (t as f32 * 23.0).sin();
    for i in 0..3 {
        c[i] += CRT_GREEN[i] * band * 0.16 * flicker;
    }

    // 亮度上限：白字在纯白桌面透上来时仍 ≥ 4.5:1
    aurora_cap_luma(&mut c, 0.12);

    let a = crt_alpha(expand, v);
    let q = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    Color32::from_rgba_unmultiplied(q(c[0]), q(c[1]), q(c[2]), q(a))
}

/// CRT 扫描线：沿岛体轮廓逐行裁剪的细横线（不越出圆角 / 刘海轮廓）。
/// `rows` 为 `shape::sections` 的 (y, 左, 右) 行表（帧坐标），`map` 把帧坐标映射回屏幕。
pub fn crt_scanlines(
    painter: &egui::Painter,
    rows: &[(f32, f32, f32)],
    map: crate::render::shape::EdgeMap,
    step: f32,
    alpha: u8,
) {
    if rows.len() < 2 || step <= 0.5 {
        return;
    }
    let top = rows[0].0;
    let bottom = rows[rows.len() - 1].0;
    let color = Color32::from_black_alpha(alpha);
    let mut i = 0usize;
    let mut y = top + step * 0.5;
    while y < bottom {
        while i + 1 < rows.len() && rows[i + 1].0 < y {
            i += 1;
        }
        let (ya, la, ra) = rows[i];
        let (yb, lb, rb) = rows[(i + 1).min(rows.len() - 1)];
        let span = (yb - ya).max(1e-4);
        let t = ((y - ya) / span).clamp(0.0, 1.0);
        let l = la + (lb - la) * t;
        let r = ra + (rb - ra) * t;
        if r - l > 1.0 {
            let a = map.apply(Pos2::new(l, y));
            let b = map.apply(Pos2::new(r, y));
            painter.line_segment([a, b], egui::Stroke::new(1.0, color));
        }
        y += step;
    }
}

// ---------------------------------------------------------------------------
// 长虹玻璃：乳白半透底 + 细密竖向圆柱棱纹
// ---------------------------------------------------------------------------

/// 棱纹周期（逻辑像素）：一根棱约 15px。
const FLUTE_PERIOD: f32 = 15.0;

/// 长虹玻璃：把一个顶点合成成颜色（未预乘）。`x/y` 是岛体局部坐标。
///
/// 每根棱是一段圆柱面：左侧迎光一条细高光、右侧背光一条柔和暗带，中间平滑过渡；
/// 整体是乳白磨砂半透玻璃（顶部略亮、底部略沉），文字走浅色皮肤调色板（深墨字）。
pub fn fluted_compose(x: f32, y: f32, w: f32, h: f32, expand: f32) -> Color32 {
    let _ = w;
    let h = h.max(1.0);
    let v = (y / h).clamp(0.0, 1.0);
    let expand = expand.clamp(0.0, 1.0);

    // 棱纹剖面：p∈[0,1) 在一根棱内；高光在 0.22 处、暗带在 0.72 处
    let p = (x / FLUTE_PERIOD).rem_euclid(1.0);
    let hi = (-((p - 0.22) / 0.10).powi(2)).exp();
    let lo = (-((p - 0.72) / 0.16).powi(2)).exp();
    let ridge = hi - 0.85 * lo;

    // 乳白磨砂底（顶部略亮、底部略沉）
    let base = [0.925 - 0.03 * v, 0.940 - 0.03 * v, 0.955 - 0.025 * v];
    let white = [1.0, 1.0, 1.0];
    let shade = [0.63, 0.68, 0.75];
    let mut c = [0.0f32; 3];
    for i in 0..3 {
        c[i] = if ridge >= 0.0 {
            base[i] + (white[i] - base[i]) * ridge * 0.80
        } else {
            base[i] + (shade[i] - base[i]) * (-ridge) * 0.82
        };
    }
    // 整体不透明度：收起 ~0.89，展开顶部略实、底部略透；高光处稍实、暗带处稍透，更像玻璃
    let a = (0.88 + 0.04 * expand - 0.05 * v * expand + 0.05 * hi - 0.06 * lo).clamp(0.72, 0.96);

    let q = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    Color32::from_rgba_unmultiplied(q(c[0]), q(c[1]), q(c[2]), q(a))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::glass::contrast;

    #[test]
    fn deterministic_star_positions_are_bounded() {
        // 星点位置公式对任意 idx 都落在 [0,1)，保证始终画在形状内。
        for i in 0..100usize {
            let fx = fract((i as f32 + 1.0) * 0.61803398875);
            let fy = fract((i as f32 + 1.0) * 0.41421356237);
            assert!(fx >= 0.0 && fx < 1.0);
            assert!(fy >= 0.0 && fy < 1.0);
        }
    }

    #[test]
    fn aurora_white_text_stays_readable_even_over_a_white_desktop() {
        let f = |v: u8| v as f32 / 255.0;
        for expand in [0.0, 0.5, 1.0] {
            for yi in 0..15 {
                for xi in 0..22 {
                    let c = aurora_compose(xi as f32 * 20.0, yi as f32 * 10.0, 419.0, 140.0, 0.0, expand);
                    let [r, g, b, al] = c.to_srgba_unmultiplied();
                    let al = al as f32 / 255.0;
                    // 最坏情况：纯白桌面从半透明底透上来
                    let seen = [f(r) * al + (1.0 - al), f(g) * al + (1.0 - al), f(b) * al + (1.0 - al)];
                    let ratio = contrast(seen, [1.0, 1.0, 1.0]);
                    assert!(ratio >= 4.5, "expand={expand} 在 ({xi},{yi}) 处白字对比度只有 {ratio:.2}");
                }
            }
        }
    }

    #[test]
    fn aurora_ribbon_is_continuous_across_the_width() {
        // 真实极光是横贯天空的连续光帘，不是散落的光斑：任一水平位置、任一时刻都应有明亮的光带经过。
        for t in [0.0, 3.0, 7.5] {
            for i in 0..=20 {
                let u = i as f32 / 20.0;
                let mut best = 0u8;
                for j in 0..=28 {
                    let v = j as f32 / 28.0;
                    let c = aurora_compose(u * 419.0, v * 140.0, 419.0, 140.0, t, 1.0);
                    let [_, g, _, _] = c.to_srgba_unmultiplied();
                    best = best.max(g);
                }
                assert!(best >= 55, "t={t} u={u:.2} 处没有连续光带经过：最亮绿通道只有 {best}");
            }
        }
    }

    #[test]
    fn aurora_bands_are_colored_not_gray() {
        let mut most_saturated = 0i32;
        for yi in 0..15 {
            for xi in 0..22 {
                let c = aurora_compose(xi as f32 * 20.0, yi as f32 * 10.0, 419.0, 140.0, 0.0, 1.0);
                let [r, g, b, _] = c.to_srgba_unmultiplied();
                let spread = r.max(g).max(b) as i32 - r.min(g).min(b) as i32;
                most_saturated = most_saturated.max(spread);
            }
        }
        assert!(most_saturated >= 40, "极光应当有明显色相而不是灰底：最大色差 {most_saturated}");
    }

    #[test]
    fn aurora_bands_flow_over_time() {
        let sample = |t: f64| -> Vec<Color32> {
            (0..30).map(|i| aurora_compose(i as f32 * 14.0, 55.0, 419.0, 140.0, t, 1.0)).collect()
        };
        let s0 = sample(0.0);
        let s1 = sample(6.0);
        let moved = s0.iter().zip(&s1).any(|(x, y)| {
            let (p, q) = (x.to_srgba_unmultiplied(), y.to_srgba_unmultiplied());
            (p[0] as i32 - q[0] as i32).abs() + (p[1] as i32 - q[1] as i32).abs() + (p[2] as i32 - q[2] as i32).abs() > 6
        });
        assert!(moved, "光带应当随时间流动");
    }

    #[test]
    fn aurora_expansion_keeps_the_pill_translucent_and_the_panel_more_opaque() {
        let collapsed = aurora_compose(50.0, 5.0, 163.0, 30.0, 0.0, 0.0);
        let [_, _, _, al] = collapsed.to_srgba_unmultiplied();
        assert!(al >= 220 && al <= 240, "收起药丸要半透：alpha={al}");
        let top = aurora_compose(50.0, 5.0, 419.0, 140.0, 0.0, 1.0);
        let bottom = aurora_compose(50.0, 135.0, 419.0, 140.0, 0.0, 1.0);
        assert!(top.a() > bottom.a(), "展开顶部要比底部更实");
        assert!(bottom.a() >= 200, "展开底部仍要保持可读的实度：{}", bottom.a());
    }

    #[test]
    fn aurora_neighboring_samples_are_smooth() {
        let mut prev = aurora_compose(0.0, 70.0, 419.0, 140.0, 0.0, 1.0);
        for i in 1..80 {
            let cur = aurora_compose(i as f32 * 5.0, 70.0, 419.0, 140.0, 0.0, 1.0);
            let sum = |c: Color32| { let [r, g, b, _] = c.to_srgba_unmultiplied(); r as i32 + g as i32 + b as i32 };
            let step = (sum(cur) - sum(prev)).abs();
            assert!(step <= 120, "第 {i} 个采样点亮度跳了 {step}，光带不连续");
            prev = cur;
        }
    }

    #[test]
    fn crt_white_text_stays_readable_even_over_a_white_desktop() {
        let f = |v: u8| v as f32 / 255.0;
        for expand in [0.0, 0.5, 1.0] {
            for yi in 0..15 {
                for xi in 0..22 {
                    for t in [0.0, 2.0, 4.5] {
                        let c = crt_compose(xi as f32 * 20.0, yi as f32 * 10.0, 419.0, 140.0, t, expand);
                        let [r, g, b, al] = c.to_srgba_unmultiplied();
                        let al = al as f32 / 255.0;
                        let seen = [f(r) * al + (1.0 - al), f(g) * al + (1.0 - al), f(b) * al + (1.0 - al)];
                        let ratio = contrast(seen, [1.0, 1.0, 1.0]);
                        assert!(ratio >= 4.5, "expand={expand} t={t} 在 ({xi},{yi}) 处白字对比度只有 {ratio:.2}");
                    }
                }
            }
        }
    }

    #[test]
    fn crt_sweep_band_travels_downward_over_time() {
        // 回扫亮带：同一竖直线上最亮的位置应随时间向下移动。
        let brightest_v = |t: f64| -> f32 {
            let mut best = (0.0f32, -1.0f32);
            for j in 0..=60 {
                let v = j as f32 / 60.0;
                let c = crt_compose(210.0, v * 140.0, 419.0, 140.0, t, 1.0);
                let [_, g, _, _] = c.to_srgba_unmultiplied();
                if g as f32 > best.1 { best = (v, g as f32); }
            }
            best.0
        };
        // CRT_SWEEP=0.16：t=1s 时亮带约在 v=0.16*1*1.3-0.15≈0.06，t=2s 时约 0.27，t=3s 时约 0.47。
        let a = brightest_v(1.0);
        let b = brightest_v(2.0);
        let c = brightest_v(3.0);
        assert!(a < b && b < c, "回扫亮带应随时间下移：{a:.2} → {b:.2} → {c:.2}");
        assert!(c - a > 0.25, "3 秒内亮带应明显下移：{a:.2} → {c:.2}");
    }

    #[test]
    fn crt_scanlines_stay_inside_the_island_outline() {
        let ctx = egui::Context::default();
        let _ = ctx.run_ui(egui::RawInput::default(), |ui| {
            let painter = ui.painter().clone();
            let rect = Rect::from_min_size(Pos2::new(40.0, 20.0), egui::vec2(240.0, 100.0));
            // 胶囊形：圆角 = 高度一半，靠近上下两端的扫描线必须比中间短。
            let (map, frame) = crate::render::shape::EdgeMap::of(rect, crate::model::Dock::Top);
            let mut rows = crate::render::shape::sections(frame, 0.0, 8.0, 50.0);
            let mid = frame.center().y;
            rows.retain(|row| row.0 > mid && row.0 >= frame.bottom() - 50.0);
            let top = rows.iter().rev().map(|&(y, l, r)| (2.0 * mid - y, l, r)).collect::<Vec<_>>();
            rows.splice(0..0, top);
            let before = crate::skin_paint::shape_count(&ctx, painter.layer_id());
            crt_scanlines(&painter, &rows, map, 3.0, 90);
            let after = crate::skin_paint::shape_count(&ctx, painter.layer_id());
            assert!(after - before > 20, "应画出足够多的扫描线：{}", after - before);
            // 检查每条线都在岛体矩形内，且最上/最下的线明显短于中间。
            let mut lens: Vec<(f32, f32)> = Vec::new();
            ctx.graphics_mut(|g| {
                for e in g.entry(painter.layer_id()).all_entries().skip(before) {
                    if let egui::Shape::LineSegment { points, .. } = &e.shape {
                        for p in points { assert!(rect.expand(0.6).contains(*p), "扫描线越出岛体：{p:?}"); }
                        lens.push((points[0].y, (points[1].x - points[0].x).abs()));
                    }
                }
            });
            let widest = lens.iter().map(|l| l.1).fold(0.0f32, f32::max);
            let top_line = lens.iter().min_by(|a, b| a.0.partial_cmp(&b.0).unwrap()).unwrap();
            assert!(top_line.1 < widest - 8.0, "胶囊顶端的扫描线应被圆角裁短：{} vs {widest}", top_line.1);
        });
    }

    #[test]
    fn fluted_ribs_alternate_light_and_shadow() {
        // 长虹玻璃：沿水平方向应有规律的明暗棱纹，周期约 FLUTE_PERIOD。
        let y = 60.0;
        let lum = |x: f32| { let c = fluted_compose(x, y, 419.0, 140.0, 1.0); let [r, g, b, _] = c.to_srgba_unmultiplied(); r as i32 + g as i32 + b as i32 };
        let mut maxs: Vec<f32> = Vec::new();
        let mut prev = lum(0.0);
        let mut rising = true;
        for i in 1..=419 {
            let x = i as f32;
            let cur = lum(x);
            if rising && cur < prev { maxs.push(x - 1.0); rising = false; }
            else if !rising && cur > prev { rising = true; }
            prev = cur;
        }
        let range = (0..=419).map(|i| lum(i as f32)).max().unwrap() - (0..=419).map(|i| lum(i as f32)).min().unwrap();
        assert!(range >= 45, "棱纹明暗对比应明显：{range}");
        assert!(maxs.len() >= 20, "419px 宽应有 20+ 根棱：{}", maxs.len());
        for pair in maxs.windows(2) {
            let period = pair[1] - pair[0];
            assert!((period - FLUTE_PERIOD).abs() <= 2.0, "棱纹周期应约 {FLUTE_PERIOD}px：{period}");
        }
    }

    #[test]
    fn fluted_ink_stays_readable_over_white_and_black_desktops() {
        // 浅色长虹玻璃配深墨字（调色板 ink=(26,30,38)）：无论背后是白桌面还是黑桌面都要清晰。
        let f = |v: u8| v as f32 / 255.0;
        let ink = [26.0 / 255.0, 30.0 / 255.0, 38.0 / 255.0];
        for expand in [0.0, 0.5, 1.0] {
            for yi in 0..15 {
                for xi in 0..22 {
                    let c = fluted_compose(xi as f32 * 20.0, yi as f32 * 10.0, 419.0, 140.0, expand);
                    let [r, g, b, al] = c.to_srgba_unmultiplied();
                    let al = al as f32 / 255.0;
                    for desktop in [[0.0, 0.0, 0.0], [1.0, 1.0, 1.0]] {
                        let seen = [f(r) * al + desktop[0] * (1.0 - al), f(g) * al + desktop[1] * (1.0 - al), f(b) * al + desktop[2] * (1.0 - al)];
                        let ratio = contrast(seen, ink);
                        assert!(ratio >= 4.5, "expand={expand} 在 ({xi},{yi}) 处墨字对比度只有 {ratio:.2}");
                    }
                }
            }
        }
    }

    #[test]
    fn fluted_glass_is_translucent_and_brighter_at_the_top_when_expanded() {
        let collapsed = fluted_compose(50.0, 5.0, 163.0, 30.0, 0.0);
        let [_, _, _, al] = collapsed.to_srgba_unmultiplied();
        assert!(al >= 205 && al <= 245, "收起药丸应半透：alpha={al}");
        let top = fluted_compose(50.0, 5.0, 419.0, 140.0, 1.0);
        let bottom = fluted_compose(50.0, 135.0, 419.0, 140.0, 1.0);
        assert!(top.a() > bottom.a(), "展开顶部应比底部更实");
        let sum = |c: Color32| { let [r, g, b, _] = c.to_srgba_unmultiplied(); r as i32 + g as i32 + b as i32 };
        assert!(sum(top) >= sum(bottom), "顶部应比底部更亮");
    }

    /// 跑一帧 starfield 并把 painter 写出的形状收集出来（不走完整 App 帧）。
    fn starfield_shapes(rect: Rect, t: f64, scale: f32) -> Vec<Shape> {
        let ctx = egui::Context::default();
        let mut shapes = Vec::new();
        let _ = ctx.run_ui(egui::RawInput::default(), |ui| {
            let painter = ui.painter().clone();
            let before = crate::skin_paint::shape_count(&ctx, painter.layer_id());
            starfield(&painter, rect, t, scale);
            ctx.graphics_mut(|g| {
                for e in g.entry(painter.layer_id()).all_entries().skip(before) {
                    shapes.push(e.shape.clone());
                }
            });
        });
        shapes
    }

    fn circle_centers(shapes: &[Shape]) -> Vec<Pos2> {
        shapes.iter().filter_map(|s| match s {
            Shape::Circle(c) => Some(c.center),
            _ => None,
        }).collect()
    }

    #[test]
    fn starfield_star_positions_are_deterministic_and_inside_the_rect() {
        let rect = Rect::from_min_size(Pos2::new(10.0, 20.0), egui::vec2(419.0, 140.0));
        let a = starfield_shapes(rect, 1.25, 1.0);
        let b = starfield_shapes(rect, 1.25, 1.0);
        let ca = circle_centers(&a);
        let cb = circle_centers(&b);
        assert!(ca.len() >= 120, "419×140 应有约 120 颗星及流星头：{}", ca.len());
        assert_eq!(ca, cb, "同一时刻星点位置必须确定且不抖动");
        for p in &ca {
            assert!(rect.contains(*p), "星点应画在岛体矩形内：{p:?}");
        }
        // 不同时刻：第一颗流星在 0~1.1s 内活跃，尾迹线段端点应随时间移动。
        let c = starfield_shapes(rect, 0.5, 1.0);
        let lines = |sh: &[Shape]| -> Vec<[Pos2; 2]> {
            sh.iter().filter_map(|s| match s {
                Shape::LineSegment { points, .. } => Some(*points),
                _ => None,
            }).collect()
        };
        assert!(lines(&a).len() >= 2, "应有星座连线/流星尾迹：{}", lines(&a).len());
        assert_ne!(lines(&a), lines(&c), "流星随时间移动，尾迹端点应变化");
    }

    #[test]
    fn starfield_draws_constellation_lines_and_meteor_trails_in_expanded_state() {
        let rect = Rect::from_min_size(Pos2::new(0.0, 0.0), egui::vec2(419.0, 140.0));
        // t=0.5 时第一颗流星处于活跃段中段（phase 0.5 < 1.1s，头部已进入岛内）。
        let shapes = starfield_shapes(rect, 0.5, 1.0);
        let circles = shapes.iter().filter(|s| matches!(s, Shape::Circle(_))).count();
        let lines = shapes.iter().filter(|s| matches!(s, Shape::LineSegment { .. })).count();
        assert!(circles >= 120, "星点至少 120 颗：{circles}");
        assert!(lines >= 6, "应有星座连线 + 6 段流星尾迹：{lines}");
        // 星座连线是淡蓝细线（Color32 内部预乘，还原非预乘通道会有 ±几级舍入误差）。
        let blue_lines = shapes.iter().filter(|s| match s {
            Shape::LineSegment { stroke, .. } => {
                let [r, g, b, _] = stroke.color.to_srgba_unmultiplied();
                (r as i32 - 150).abs() <= 4 && (g as i32 - 190).abs() <= 4 && b >= 250
            }
            _ => false,
        }).count();
        assert!(blue_lines >= 1, "应存在淡蓝星座连线：{blue_lines}");
    }

    #[test]
    fn starfield_skips_tiny_rect() {
        for sz in [4.0f32, 7.5] {
            let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(sz, sz));
            assert!(starfield_shapes(rect, 0.0, 1.0).is_empty(), "{sz}px 小矩形不应画出任何图形");
        }
        let thin = Rect::from_min_size(Pos2::ZERO, egui::vec2(100.0, 6.0));
        assert!(starfield_shapes(thin, 0.0, 1.0).is_empty(), "高度不足 8px 也不应绘制");
    }
}
