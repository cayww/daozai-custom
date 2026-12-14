#![allow(dead_code)]
//! 系统性能：展开页、常驻徽标、侧边停靠与设置。
//!
//! 展开页先是总览：处理器、显卡、内存三张「玻璃液位」卡，磁盘和网络两张霓虹曲线卡；点哪张进哪类硬件的详情。
//! 底部程序区左右两栏并排「CPU 最高」和「内存最多」，只看不点。
//! 详情页是五个孪生版式：顶部带迷你曲线的页签条，左侧大环与三行读数，右上主视图，右下三行列表。
//! 质感取自玻璃格：染色的暗底、霓虹描边、底边发亮，格子里的细颗粒随负载闪烁。
use crate::{
    app::{App, PERFORMANCE_PAGE},
    paint::{alpha, mix, Card, H},
    performance::{BarStyle, CustomColumn, Metric, Process, Reading, View},
    theme::W,
};
use eframe::egui::{self, Color32, Pos2};
use std::collections::VecDeque;
use std::f32::consts::{FRAC_PI_2, TAU};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

// ---------- 配色：每类硬件一种主色，次级读数（上传、写入）取主色的浅色 ----------
pub(crate) const CPU_COLOR: Color32 = Color32::from_rgb(99, 218, 207);
const GPU: Color32 = Color32::from_rgb(171, 156, 245);
const RAM: Color32 = Color32::from_rgb(233, 189, 117);
const NET: Color32 = Color32::from_rgb(110, 178, 250);
const DISK: Color32 = Color32::from_rgb(240, 146, 170);
const INK: Color32 = Color32::from_rgb(236, 240, 244);
const MUTED: Color32 = Color32::from_rgb(150, 158, 168);
const FAINT: Color32 = Color32::from_rgb(98, 104, 114);
const GRID: Color32 = Color32::from_rgb(44, 48, 55);
const SURFACE: Color32 = Color32::from_rgb(24, 26, 30);
const RAISED: Color32 = Color32::from_rgb(36, 39, 45);
const HOT: Color32 = Color32::from_rgb(255, 128, 102);
const KERNEL: Color32 = Color32::from_rgb(246, 138, 108);
const COLORS: [Color32; 3] = [CPU_COLOR, GPU, RAM];
const LETTERS: [&str; 3] = ["C", "G", "M"];

/// 展开页高度：总览要像一块小屏，比其它页高。
pub(crate) const PAGE_H: f32 = 360.0;
/// 正文左右边界（导航箭头之间）。
const LEFT: f32 = 37.0;
const RIGHT: f32 = 381.0;
// 总览：三张硬件卡、两张吞吐卡、一张程序排行
const CARD_GAP: f32 = 7.0;
const TOP_Y: f32 = 36.0;
const TOP_H: f32 = 134.0;
const IO_Y: f32 = TOP_Y + TOP_H + CARD_GAP;
const IO_H: f32 = 46.0;
const APP_Y: f32 = IO_Y + IO_H + CARD_GAP;
const APP_H: f32 = 114.0;
/// 总览底部的程序表。
const APP_CARD: [f32; 4] = [LEFT, APP_Y, RIGHT - LEFT, APP_H];
// 详情页：页签条
const TAB_Y: f32 = 36.0;
const TAB_H: f32 = 44.0;
const TAB_GAP: f32 = 5.0;
// 详情页：左列大环与读数，右列主视图与列表
const HERO_X: f32 = 89.0;
const HERO_Y: f32 = 156.0;
const HERO_R: f32 = 40.0;
const SIDE_R: f32 = 141.0;
const COL_X: f32 = 161.0;
const COL_W: f32 = RIGHT - COL_X;
const VIZ_Y: f32 = 104.0;
const VIZ_H: f32 = 96.0;
const LIST_Y: f32 = 234.0;
/// 列表行距。
const ROW: f32 = 18.0;
const BODY_BOTTOM: f32 = APP_Y + APP_H;
const GB: f64 = 1073741824.0;
/// 颗粒闪烁的刷新间隔：只在展开页可见时按这个节奏重绘，不跑满帧。
const SHIMMER: Duration = Duration::from_millis(90);

fn tab_w() -> f32 {
    (RIGHT - LEFT - TAB_GAP * 4.) / 5.
}
fn top_card(i: usize) -> [f32; 4] {
    let w = (RIGHT - LEFT - CARD_GAP * 2.) / 3.;
    [LEFT + i as f32 * (w + CARD_GAP), TOP_Y, w, TOP_H]
}
fn io_card(i: usize) -> [f32; 4] {
    let w = (RIGHT - LEFT - CARD_GAP) / 2.;
    [LEFT + i as f32 * (w + CARD_GAP), IO_Y, w, IO_H]
}
/// 总览里通向详情页的卡片位置（处理器、显卡、内存、磁盘、网络）。
fn overview_card(view: View) -> [f32; 4] {
    match view {
        View::Cpu | View::Overview => top_card(0),
        View::Gpu => top_card(1),
        View::Memory => top_card(2),
        View::Disk => io_card(0),
        View::Network => io_card(1),
    }
}
/// 测试用：总览卡片中心、详情页签中心、返回按钮中心。
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn overview_card_center(view: View) -> (f32, f32) {
    let [x, y, w, h] = overview_card(view);
    (x + w / 2., y + h / 2.)
}
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn view_tab_center(i: usize) -> (f32, f32) {
    (LEFT + i as f32 * (tab_w() + TAB_GAP) + tab_w() / 2., TAB_Y + TAB_H / 2.)
}
pub(crate) const BACK: [f32; 4] = [81.0, 10.0, 26.0, 18.0];

fn view_color(view: View) -> Color32 {
    match view {
        View::Cpu | View::Overview => CPU_COLOR,
        View::Gpu => GPU,
        View::Memory => RAM,
        View::Disk => DISK,
        View::Network => NET,
    }
}
fn secondary(color: Color32) -> Color32 {
    mix(color, INK, 0.5)
}
fn percent(value: Option<f32>) -> String {
    value.map_or_else(|| "—".into(), |n| format!("{n:.0}%"))
}
fn speed(value: Option<f32>) -> String {
    let Some(n) = value else {
        return "—".into();
    };
    for (unit, factor) in [("GB/s", 1e9), ("MB/s", 1e6), ("KB/s", 1e3)] {
        if n >= factor {
            let v = n / factor;
            return if v >= 100. { format!("{v:.0} {unit}") } else { format!("{v:.1} {unit}") };
        }
    }
    format!("{n:.0} B/s")
}
/// 速率拆成数字和单位，大环中心分两行排。
fn speed_parts(value: Option<f32>) -> (String, String) {
    let text = speed(value);
    match text.split_once(' ') {
        Some((n, unit)) => (n.into(), unit.into()),
        None => (text, String::new()),
    }
}
/// 字节数，按 Windows 的习惯用 1024 进制、写作 GB / MB。
fn bytes(n: u64) -> String {
    let v = n as f64;
    if v >= 1024. * GB {
        format!("{:.1} TB", v / 1024. / GB)
    } else if v >= GB {
        if v >= 100. * GB { format!("{:.0} GB", v / GB) } else { format!("{:.1} GB", v / GB) }
    } else if v >= 1048576. {
        format!("{:.0} MB", v / 1048576.)
    } else {
        format!("{:.0} KB", v / 1024.)
    }
}
fn capacity(value: Option<(u64, u64)>) -> String {
    value.map_or_else(|| "—".into(), |(used, total)| {
        let (u, t) = (used as f64 / GB, total as f64 / GB);
        if t >= 100. { format!("{u:.0} / {t:.0} GB") } else { format!("{u:.1} / {t:.1} GB") }
    })
}
fn link(bits: u64) -> String {
    if bits >= 1_000_000_000 { format!("{:.1} Gbps", bits as f64 / 1e9) } else { format!("{:.0} Mbps", bits as f64 / 1e6) }
}
/// 内存构成：程序（已用减去内核常驻）、内核、缓存（可随时回收，在可用里），以及剩下的空闲。
fn memory_parts(r: &Reading) -> ([(&'static str, u64, Color32); 3], u64) {
    let (used, total) = r.memory.unwrap_or((0, 0));
    let kernel = r.memory_kernel.unwrap_or(0).min(used);
    // 可用 = 备用缓存 + 空闲。空闲直接读系统计数器，缓存取差值，三处数字始终对得上；
    // 读不到计数器时才退回系统缓存的大小（它统计口径不同，可能比可用还大，所以要截住）。
    let available = total.saturating_sub(used);
    let (cache, free) = match r.memory_free {
        Some(free) => (available - free.min(available), free.min(available)),
        None => {
            let cache = r.memory_cache.unwrap_or(0).min(available);
            (cache, available - cache)
        }
    };
    // 缓存属于「可用」：颜色压暗一半，在条上和真正被占用的程序、内核明显区分开。
    ([(crate::t!("performance_ui.apps"), used - kernel, RAM), (crate::t!("performance_ui.kernel"), kernel, KERNEL), (crate::t!("performance_ui.cache"), cache, mix(mix(RAM, NET, 0.75), SURFACE, 0.5))], free)
}
fn share(value: Option<(u64, u64)>) -> Option<f32> {
    value.filter(|&(_, total)| total > 0).map(|(used, total)| used as f32 / total as f32)
}
fn temperature_color(value: Option<f32>) -> Color32 {
    match value {
        Some(t) if t >= 85. => HOT,
        Some(t) if t >= 75. => RAM,
        _ => INK,
    }
}
fn temperature(value: Option<f32>) -> String {
    value.map_or_else(|| "—".into(), |v| format!("{v:.0} °C"))
}
fn metric(r: &Reading, i: usize) -> Option<f32> {
    [r.cpu, r.gpu, r.ram()][i]
}
fn sum2(values: [Option<f32>; 2]) -> Option<f32> {
    match values {
        [None, None] => None,
        [a, b] => Some(a.unwrap_or(0.) + b.unwrap_or(0.)),
    }
}
fn resident_value(m: Metric, r: &Reading) -> String {
    match m {
        Metric::Cpu => percent(r.cpu),
        Metric::CpuTemp => r.cpu_temp.map_or_else(|| "—".into(), |t| format!("{t:.0}°C")),
        Metric::Gpu => percent(r.gpu),
        Metric::Ram => percent(r.ram()),
        Metric::Vram => r.video_memory.map_or_else(|| "—".into(), |(used, _)| format!("{:.1} GB", used as f64 / GB)),
        Metric::GpuTemp => r.gpu_temp.map_or_else(|| "—".into(), |t| format!("{t:.0}°C")),
        Metric::Download => speed(r.network[0]),
        Metric::Upload => speed(r.network[1]),
        Metric::Read => speed(r.disk[0]),
        Metric::Write => speed(r.disk[1]),
        Metric::CpuPower => r.cpu_watts.map_or_else(|| "—".into(), |w| format!("{w:.1} W")),
        Metric::GpuPower => r.gpu_watts.map_or_else(|| "—".into(), |w| format!("{w:.1} W")),
    }
}
/// 显卡功耗的标签按驱动给的量程说明是整卡 / 封装还是核心。
fn resident_metric_label(m: Metric, r: &Reading) -> &'static str {
    use crate::performance::GpuPowerKind::*;
    if m == Metric::GpuPower {
        return match r.gpu_power_kind {
            Some(Board) => crate::t!("performance_ui.gpu_board"),
            Some(Package) => crate::t!("performance_ui.gpu_pkg"),
            Some(Core) => crate::t!("performance_ui.gpu_core"),
            None => m.label(),
        };
    }
    m.label()
}

fn metric_color(m: Metric) -> Color32 {
    match m {
        Metric::Cpu | Metric::CpuTemp | Metric::CpuPower => CPU_COLOR,
        Metric::Gpu | Metric::Vram | Metric::GpuTemp | Metric::GpuPower => GPU,
        Metric::Ram => RAM,
        Metric::Download => NET,
        Metric::Upload => secondary(NET),
        Metric::Read => DISK,
        Metric::Write => secondary(DISK),
    }
}

fn paint_rate_column(c: &Card, left: f32, rates: [Metric; 2], r: &Reading) {
    c.seg((left - 4., 8.), (left - 4., 22.), 1., GRID);
    for (i, m) in rates.into_iter().enumerate() {
        let y = 9.5 + i as f32 * 11.5;
        c.centered_text(left, y, m.rate_label().unwrap(), 8.5, W::Bold, metric_color(m), H::Left);
        c.centered_text(left + 60., y, &resident_value(m, r), 9.5, W::Bold, INK, H::Right);
    }
}

/// 整数哈希到 0..1，颗粒的位置、相位都由它决定，同一格每帧一致。
fn hash(a: u32, b: u32) -> f32 {
    let mut x = a.wrapping_mul(0x9E37_79B1) ^ b.wrapping_mul(0x85EB_CA77).rotate_left(13);
    x ^= x >> 15;
    x = x.wrapping_mul(0x2C1B_3C6D);
    x ^= x >> 12;
    (x & 0xFFFF) as f32 / 65535.
}

/// 环形占用：从正上方顺时针走，两端圆头，进度弧始终落在轨道里；
/// `glow` 时弧中间再走一道细亮芯，末端一颗亮点，光都收在轨道宽度以内，不往外溢。
fn gauge(c: &Card, x: f32, y: f32, r: f32, width: f32, value: Option<f32>, color: Color32, glow: bool) {
    c.track(x, y, r, width, alpha(color, 0.12));
    let Some(v) = value.map(|v| v.clamp(0., 100.) / 100.).filter(|v| *v > 0.004) else {
        return;
    };
    let (a0, a1) = (-FRAC_PI_2, -FRAC_PI_2 + TAU * v);
    c.arc(x, y, r, a0, a1, width, color);
    for a in [a0, a1] {
        c.circle(x + r * a.cos(), y + r * a.sin(), width / 2., color);
    }
    if glow {
        c.arc(x, y, r, a0, a1, width * 0.3, alpha(mix(color, Color32::WHITE, 0.45), 0.55));
        let (ex, ey) = (x + r * a1.cos(), y + r * a1.sin());
        c.glow(ex, ey, width * 0.5, alpha(mix(color, Color32::WHITE, 0.4), 0.6));
        c.circle(ex, ey, width * 0.2, mix(color, Color32::WHITE, 0.75));
    }
}

/// 点是否落在圆角矩形内（留 `pad` 的边距），颗粒不会漏出圆角。
fn inside_round(rect: [f32; 4], r: f32, px: f32, py: f32, pad: f32) -> bool {
    let [x, y, w, h] = rect;
    let (l, t, rr, b) = (x + pad, y + pad, x + w - pad, y + h - pad);
    if px < l || px > rr || py < t || py > b {
        return false;
    }
    let r = (r - pad).max(0.);
    let cx = px.clamp(l + r, rr - r);
    let cy = py.clamp(t + r, b - r);
    (px - cx).powi(2) + (py - cy).powi(2) <= r * r
}

/// 颗粒网格：3 点间距、1.6 点见方的小方块。
const PITCH: f32 = 3.0;
const DOT: f32 = 1.6;

/// 玻璃体：染色的暗底，上淡下浓。
fn glass_body(c: &Card, rect: [f32; 4], r: f32, color: Color32, k: f32) {
    let [x, y, w, h] = rect;
    c.vgrad(x, y, w, h, r, alpha(color, 0.04 * k), alpha(color, 0.20 * k));
}

/// 玻璃的边：霓虹细边、底边一道亮线、顶边一丝高光。
fn glass_rim(c: &Card, rect: [f32; 4], r: f32, color: Color32, k: f32) {
    let [x, y, w, h] = rect;
    c.stroke(x + 0.5, y + 0.5, w - 1., h - 1., r, 1., alpha(mix(color, Color32::WHITE, 0.1), 0.85 * k));
    let inset = r.max(1.5);
    if w > inset * 2. {
        c.seg((x + inset, y + h - 0.9), (x + w - inset, y + h - 0.9), 1.4, alpha(mix(color, Color32::WHITE, 0.4), k));
        c.seg((x + inset, y + 1.1), (x + w - inset, y + 1.1), 0.8, alpha(Color32::WHITE, 0.10 * k));
    }
}

/// 颗粒：网格按整块玻璃 `shape` 对齐（分段条跨段连续），只画 `area` 里、横向落在 `span` 内的格。
/// `lit` 时越靠底越密、各自闪烁，`energy`（0..1）越高越密、闪得越快；没亮的格留一点底纹。
#[allow(clippy::too_many_arguments)]
fn cells(c: &Card, shape: [f32; 4], r: f32, area: [f32; 4], span: (f32, f32), color: Color32, energy: f32, t: f64, seed: u32, k: f32, lit: bool) {
    let [sx, sy, sw, sh] = shape;
    let [ax, ay, aw, ah] = area;
    let cols = ((sw - 1.4) / PITCH).floor().max(0.) as u32;
    let rows = ((sh - 1.4) / PITCH).floor().max(0.) as u32;
    let ox = sx + (sw - cols as f32 * PITCH) / 2. + (PITCH - DOT) / 2.;
    let oy = sy + (sh - rows as f32 * PITCH) / 2. + (PITCH - DOT) / 2.;
    let energy = energy.clamp(0., 1.);
    let speed = 1.2 + 3.2 * energy;
    let (top, bottom) = (ay, ay + ah);
    for i in 0..cols {
        let px = ox + i as f32 * PITCH;
        if px + DOT / 2. < span.0.max(ax) || px + DOT / 2. > span.1.min(ax + aw) {
            continue;
        }
        for j in 0..rows {
            let py = oy + j as f32 * PITCH;
            if py + DOT / 2. < top || py + DOT / 2. > bottom || !inside_round(shape, r, px + DOT / 2., py + DOT / 2., 0.9) {
                continue;
            }
            if !lit {
                c.fill(px, py, DOT, DOT, 0.3, alpha(color, 0.05 * k));
                continue;
            }
            let depth = ((py + DOT - top) / ah.max(1.)).clamp(0., 1.);
            let chance = (0.16 + 0.6 * energy) * (0.12 + 0.88 * depth.powf(1.6));
            if hash(seed.wrapping_add(i), j) > chance {
                c.fill(px, py, DOT, DOT, 0.3, alpha(color, 0.07 * k));
                continue;
            }
            let phase = hash(j.wrapping_mul(31).wrapping_add(seed), i);
            let twinkle = (0.5 + 0.5 * (t * speed as f64 * (0.6 + phase as f64) + (phase * TAU) as f64).sin()) as f32;
            let tint = mix(color, Color32::WHITE, 0.2 + 0.6 * twinkle * hash(i, j.wrapping_add(seed)));
            c.fill(px, py, DOT, DOT, 0.3, alpha(tint, (0.4 + 0.6 * twinkle) * k));
        }
    }
}

/// 竖直读数柱：一根带颗粒底纹的小圆角玻璃柱，占用从底部点亮（同一外形裁出来，不另贴内胆），顶端一道平直的亮线。
fn tank(c: &Card, rect: [f32; 4], value: Option<f32>, color: Color32, t: f64, seed: u32) {
    let [x, y, w, h] = rect;
    let r = (w * 0.2).min(3.);
    c.fill(x, y, w, h, r, alpha(color, 0.04));
    c.stroke(x + 0.5, y + 0.5, w - 1., h - 1., r, 1., alpha(color, 0.20));
    cells(c, rect, r, rect, (x, x + w), color, 0., t, seed, 1., false);
    let Some(f) = value.map(|v| (v / 100.).clamp(0., 1.)).filter(|f| *f > 0.004) else {
        return;
    };
    let top = y + h - (h * f).max(1.5);
    c.glow(x + w / 2., y + h, w * 1.6, alpha(color, 0.08 + 0.12 * f));
    let lit = c.clipped(x - 2., top, w + 4., y + h - top + 3.);
    glass_body(&lit, rect, r, color, 1.);
    cells(&lit, rect, r, [x, top, w, y + h - top], (x, x + w), color, f, t, seed, 1., true);
    glass_rim(&lit, rect, r, color, 1.);
    if f < 0.995 {
        c.glow(x + w / 2., top + 1., w * 0.8, alpha(color, 0.30));
        c.seg((x + 1.2, top + 0.7), (x + w - 1.2, top + 0.7), 1.4, mix(color, Color32::WHITE, 0.55));
    }
}

/// 横向构成条（像推文里的存储条）：整根条是一块小圆角玻璃，各段按横向范围从同一外形裁出来，
/// 描边、底边亮线和颗粒网格都跨段连续；段与段之间一道淡淡的隔断，两侧颜色互相晕开一点。
/// 已用部分的末端有一道亮边；`focus` 之外的段压暗。
#[allow(clippy::too_many_arguments)]
fn glass_bar(c: &Card, rect: [f32; 4], parts: &[(f32, Color32)], focus: Option<usize>, energy: f32, t: f64, seed: u32, key: &str) {
    let [x, y, w, h] = rect;
    let r = (h * 0.2).min(3.);
    c.fill(x, y, w, h, r, Color32::from_rgb(26, 28, 33));
    c.stroke(x + 0.5, y + 0.5, w - 1., h - 1., r, 1., Color32::from_rgb(46, 49, 57));
    cells(c, rect, r, rect, (x, x + w), Color32::from_gray(150), 0., t, seed, 1., false);
    let ctx = c.ui.ctx().clone();
    let mut left = x;
    let mut cuts: Vec<(f32, Color32, Color32, f32)> = Vec::new();
    let mut last: Option<(Color32, f32)> = None;
    for (i, (part, color)) in parts.iter().enumerate() {
        // 每段宽度平滑过渡，数据变化时条会「长」过去。
        let target = part.clamp(0., 1.) * w;
        let width = if c.live { ctx.animate_value_with_time(egui::Id::unique(("performance-glass", key, i)), target, 0.5) } else { target };
        let width = width.min(x + w - left).max(0.);
        if width < 0.5 {
            continue;
        }
        let dim = focus.is_some_and(|f| f != i);
        let k = if dim { 0.3 } else { 1. };
        let seg = c.clipped(left, y - 3., width, h + 6.);
        glass_body(&seg, rect, r, *color, k);
        cells(&seg, rect, r, rect, (left, left + width), *color, energy, t, seed.wrapping_add(i as u32 * 97), k, true);
        glass_rim(&seg, rect, r, *color, k);
        if !dim && focus.is_some() {
            c.glow(left + width / 2., y + h, width.max(h), alpha(*color, 0.25));
        }
        if let Some((prev, pk)) = last {
            cuts.push((left, prev, *color, pk.min(k)));
        }
        last = Some((*color, k));
        left += width;
    }
    // 段间隔断：两侧颜色互相晕开，中间一道细细的亮线。
    for (cx, a, b, k) in cuts {
        let blend = (h * 0.3).clamp(2., 5.);
        let mut mesh = egui::Mesh::default();
        let (top, bottom) = (y + 1.5, y + h - 1.5);
        for (dx, col) in [(-blend, alpha(b, 0.)), (0., alpha(mix(a, b, 0.5), 0.22 * k)), (blend, alpha(a, 0.))] {
            mesh.colored_vertex(c.pos(cx + dx, top), col);
            mesh.colored_vertex(c.pos(cx + dx, bottom), col);
        }
        for q in 0..2u32 {
            let i = q * 2;
            mesh.add_triangle(i, i + 1, i + 2);
            mesh.add_triangle(i + 1, i + 3, i + 2);
        }
        c.painter.add(egui::Shape::mesh(mesh));
        // 一道暗缝把两段分开，缝两侧各一条本段颜色的亮边，一眼看得出是两段。
        c.seg((cx, y + 1.), (cx, y + h - 1.), 2.4, alpha(Color32::from_rgb(12, 13, 16), 0.9 * k.max(0.6)));
        c.seg((cx - 1.7, y + 2.), (cx - 1.7, y + h - 2.), 1., alpha(mix(a, Color32::WHITE, 0.5), 0.8 * k));
        c.seg((cx + 1.7, y + 2.), (cx + 1.7, y + h - 2.), 1., alpha(mix(b, Color32::WHITE, 0.5), 0.8 * k));
    }
    // 已用部分的末端：一道带光的亮边。
    if let Some((color, k)) = last.filter(|_| left < x + w - r.max(1.5)) {
        if left > x + r {
            c.glow(left, y + h / 2., h * 0.7, alpha(color, 0.22 * k));
            c.seg((left, y + 1.5), (left, y + h - 1.5), 1.4, alpha(mix(color, Color32::WHITE, 0.55), k));
        }
    }
}

/// 在压暗的构成条上点亮一小段（从 `from` 到 `to`，按整条的比例），段的两端各一道亮边。
#[allow(clippy::too_many_arguments)]
fn glass_span(c: &Card, rect: [f32; 4], from: f32, to: f32, color: Color32, energy: f32, t: f64, seed: u32) {
    let [x, y, w, h] = rect;
    let r = (h * 0.2).min(3.);
    let (a, b) = (x + w * from.clamp(0., 1.), x + w * to.clamp(0., 1.));
    if b - a < 0.5 {
        return;
    }
    let seg = c.clipped(a, y - 3., b - a, h + 6.);
    glass_body(&seg, rect, r, color, 1.);
    cells(&seg, rect, r, rect, (a, b), color, energy.max(0.6), t, seed, 1., true);
    glass_rim(&seg, rect, r, color, 1.);
    c.glow((a + b) / 2., y + h, (b - a).max(h), alpha(color, 0.3));
    for edge in [a, b] {
        c.seg((edge, y + 1.5), (edge, y + h - 1.5), 1.4, mix(color, Color32::WHITE, 0.6));
    }
}

/// 鼠标落在右列哪一行程序上（行从 `y + 20` 起、行距 `ROW`；可见 `rows` 行，已滚过 `offset` 行，共 `total` 行）。
/// 整个列表区连成一片按最近的行算，行与行之间没有空隙，快速扫过时不会短暂落空。返回在整个列表里的名次。
fn row_hover(c: &Card, y: f32, rows: usize, offset: f32, total: usize) -> Option<usize> {
    let rows = rows.min(total);
    if !c.live || rows == 0 {
        return None;
    }
    let p = c.ui.ctx().pointer_hover_pos().map(|p| c.to_local(p))?;
    let top = y + 20. - 13.5;
    if !(COL_X - 5.0..RIGHT + 5.).contains(&p.x) || !(top..top + rows as f32 * ROW).contains(&p.y) {
        return None;
    }
    Some((((p.y - top) / ROW + offset).max(0.) as usize).min(total - 1))
}

/// CPU、内存详情的程序列表一屏几行；更多的名次滚动查看。
const LIST_ROWS: usize = 5;

/// 可滚动程序列表占的区域（页面坐标）：滚轮落在这里只滚列表，不翻页。
pub(crate) fn list_area() -> egui::Rect {
    egui::Rect::from_min_size(Pos2::new(COL_X - 6., LIST_Y + 7.), egui::vec2(RIGHT - COL_X + 18., LIST_ROWS as f32 * ROW))
}

const PROGRAM_ICON_CACHE_LIMIT: usize = 64;

#[derive(Default)]
struct ProgramIconCache {
    recent: VecDeque<(String, egui::TextureHandle, u64)>,
    drawn: Vec<egui::TextureHandle>,
}

fn program_icon_texture(ctx: &egui::Context, name: &str, image: &egui::ColorImage) -> egui::TextureId {
    let mut first = false;
    let cache = ctx.data_mut(|data| {
        data.get_temp_mut_or_insert_with(egui::Id::unique("performance-icon-cache"), || {
            first = true;
            Arc::new(Mutex::new(ProgramIconCache::default()))
        }).clone()
    });
    if first {
        let cache = Arc::downgrade(&cache);
        ctx.on_begin_pass("performance-icon-cache", Arc::new(move |ctx| {
            if ctx.viewport_id() == egui::ViewportId::ROOT {
                if let Some(cache) = cache.upgrade() {
                    cache.lock().unwrap().drawn.clear();
                }
            }
        }));
    }

    let key = name.to_lowercase();
    let pass = ctx.cumulative_pass_nr_for(egui::ViewportId::ROOT);
    let mut cache = cache.lock().unwrap();
    let texture = if let Some(index) = cache.recent.iter().position(|(name, _, _)| name == &key) {
        cache.recent.remove(index).unwrap().1
    } else {
        if cache.recent.len() == PROGRAM_ICON_CACHE_LIMIT {
            let (_, oldest, last_pass) = cache.recent.pop_front().unwrap();
            if last_pass == pass {
                // 这一帧前面画过的图标仍在绘制列表里，等下一次主窗口绘制再释放。
                cache.drawn.push(oldest);
            }
        }
        ctx.load_texture(format!("performance-icon-{key}"), image.clone(), egui::TextureOptions::LINEAR)
    };
    let id = texture.id();
    cache.recent.push_back((key, texture, pass));
    id
}

/// 程序图标：有系统图标就画图标，没有就画一个带首字母的小方块。
fn program_icon(c: &Card, x: f32, y: f32, size: f32, program: &Process, color: Color32) {
    if let Some(image) = &program.presentation.icon {
        let key = program.presentation.path.as_deref().unwrap_or(&program.name);
        let texture = program_icon_texture(c.ui.ctx(), key, image);
        let uv = egui::Rect::from_min_max(Pos2::ZERO, Pos2::new(1., 1.));
        c.painter.image(texture, c.rect(x, y, size, size), uv, Color32::WHITE);
        return;
    }
    c.fill(x, y, size, size, 3., alpha(color, 0.22));
    let letter: String = program.display_name().chars().next().map(|ch| ch.to_uppercase().collect()).unwrap_or_default();
    c.centered_text(x + size / 2., y + size / 2., &letter, size * 0.62, W::Bold, color, H::Center);
}

fn program_name(c: &Card, (x, base): (f32, f32), width: f32, size: f32, program: &Process, id: impl std::hash::Hash + std::fmt::Debug) {
    let title = program.display_name();
    let label = c.fit(title, size, W::Regular, width);
    c.text(x, base, &label, size, W::Regular, INK, H::Left);
    if c.live {
        let rect = c.rect(x - 18., base - 13., width + 18., 17.).intersect(c.painter.clip_rect());
        c.ui.interact(rect, c.ui.scope_id().with(("performance-program-name", id)), egui::Sense::hover())
            .on_hover_ui(|ui| {
                ui.label(title);
                let executable = program.executable_name();
                if title != executable {
                    ui.label(executable);
                }
            });
    }
}

/// 霓虹折线：宽而淡的光、中等的光、亮芯三层叠出来。
fn neon(c: &Card, pts: &[(f32, f32)], width: f32, color: Color32) {
    c.path(pts, width * 4.5, alpha(color, 0.06));
    c.path(pts, width * 2.2, alpha(color, 0.16));
    c.path(pts, width, mix(color, Color32::WHITE, 0.18));
}

mod perf_bar;
mod perf_cpu;
mod perf_disk;
mod perf_gpu;
mod perf_memory;
mod perf_network;
mod perf_page;
mod perf_programs;
mod perf_widgets;

impl App {
    // ---------- 采样历史 ----------

    /// 折线 + 向基线渐隐的面积填充。`fill` 为 0 时只画线；`glow` 时线是霓虹三层。返回「现在」那一点。
    #[allow(clippy::too_many_arguments)]
    fn plot(
        &self,
        c: &Card,
        value: impl Fn(&Reading) -> Option<f32>,
        rect: [f32; 4],
        seconds: f32,
        max: f32,
        color: Color32,
        width: f32,
        fill: f32,
        down: bool,
        glow: bool,
    ) -> Option<(f32, f32)> {
        let base = if down { rect[1] } else { rect[1] + rect[3] };
        let runs = self.runs(value, rect, seconds, max, down);
        for run in &runs {
            if fill > 0. && run.len() > 1 {
                let mut mesh = egui::Mesh::default();
                let top = alpha(color, fill);
                for &(px, py) in run {
                    mesh.colored_vertex(c.pos(px, py), top);
                    mesh.colored_vertex(c.pos(px, base), Color32::TRANSPARENT);
                }
                for i in 0..run.len() as u32 - 1 {
                    let k = i * 2;
                    mesh.add_triangle(k, k + 1, k + 2);
                    mesh.add_triangle(k + 1, k + 3, k + 2);
                }
                c.painter.add(egui::Shape::mesh(mesh));
            }
            if run.len() > 1 {
                if glow {
                    neon(c, run, width, color);
                } else {
                    c.path(run, width, color);
                }
            } else {
                c.circle(run[0].0, run[0].1, width * 0.6, color);
            }
        }
        runs.last()
            .and_then(|run| run.last().copied())
            .filter(|p| p.0 >= rect[0] + rect[2] * (1. - 2.5 / seconds))
    }

    // ---------- 常驻：顶部岛 ----------

    // ---------- 常驻：侧边停靠 ----------

    // ---------- 展开页 ----------

    // ---------- 总览 ----------

    // ---------- 详情 ----------

    /// 左列大环下面的读数。
    fn hero_rows<'a>(&self, c: &Card, rows: impl IntoIterator<Item = (&'a str, String, Color32)>) {
        for (i, (label, value, ink)) in rows.into_iter().enumerate() {
            let base = 238. + i as f32 * 24.;
            c.text(LEFT, base, label, 9.5, W::Regular, MUTED, H::Left);
            c.text(SIDE_R, base, &c.fit(&value, 10.5, W::Bold, 70.), 10.5, W::Bold, ink, H::Right);
        }
    }
    // ---------- 设置页 ----------

    /// 设置里的样式缩略：一段岛身，里面直接画常驻样式本身，宽的样式整体缩小。
    fn performance_style_preview(&self, ui: &egui::Ui, style: BarStyle, rect: egui::Rect, order: &[Metric]) {
        let mask = self.settings.performance_visible_metrics();
        let width = style.width(mask, order).max(40.);
        let body_w = width + 18.;
        let scale = (rect.width() / body_w).min(1.);
        let body = egui::Rect::from_center_size(rect.center(), egui::vec2(body_w * scale, 30. * scale));
        ui.painter().rect_filled(body, 15. * scale, Color32::BLACK);
        if style == BarStyle::Custom && mask == 0 {
            ui.painter().circle_stroke(body.center(), 5., egui::Stroke::new(1.4, FAINT));
            return;
        }
        let mut card = Card::new(ui, Pos2::new(body.left(), body.top()), body);
        card.s = scale;
        self.paint_performance_style(&card.ghost(), body_w / 2., style, order);
    }

}

fn metric_chip_id(metric: Metric) -> egui::Id {
    egui::Id::unique(("performance-metric", metric.bit()))
}

fn paint_metric_chip(painter: &egui::Painter, dark: bool, rect: egui::Rect, metric: Metric, on: bool, hovered: bool) {
    use crate::settings_theme::color as theme_color;
    let ctx = painter.ctx();
    let label = metric.label();
    let color = metric_color(metric);
    let font = egui::FontId::proportional(12.);
    let base = theme_color(ctx, Color32::from_rgb(29, 29, 32), Color32::from_rgb(242, 244, 247));    let fill = if on {
        mix(base, color, if dark { 0.22 } else { 0.28 })
    } else if hovered {
        theme_color(ctx, Color32::from_rgb(44, 44, 48), Color32::from_rgb(232, 235, 240))
    } else {
        base
    };
    painter.rect_filled(rect, 14., fill);
    let edge = if on {
        alpha(color, 0.8)
    } else {
        theme_color(ctx, Color32::from_rgb(58, 58, 63), Color32::from_rgb(214, 218, 224))
    };
    painter.rect_stroke(rect, 14., egui::Stroke::new(1., edge), egui::StrokeKind::Inside);
    let dot = rect.left_center() + egui::vec2(12., 0.);
    if on {
        painter.circle_filled(dot, 3., color);
    } else {
        painter.circle_stroke(dot, 2.6, egui::Stroke::new(1.1, theme_color(ctx, Color32::from_gray(120), Color32::from_gray(150))));
    }
    let ink = theme_color(
        ctx,
        if on { Color32::WHITE } else { Color32::from_gray(200) },
        if on { Color32::from_rgb(30, 34, 41) } else { Color32::from_gray(80) },
    );
    painter.text(rect.left_center() + egui::vec2(20., 0.), egui::Align2::LEFT_CENTER, label, font, ink);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draw_program_icons(ctx: &egui::Context, names: &[usize]) -> egui::FullOutput {
        let image = std::sync::Arc::new(egui::ColorImage::new([1, 1], vec![Color32::WHITE]));
        ctx.run_ui(egui::RawInput::default(), |ui| {
            let card = Card::new(ui, Pos2::ZERO, ui.max_rect());
            for name in names {
                let process = Process {
                    name: format!("App-{name}"),
                    presentation: crate::performance::ProcessPresentation { icon: Some(image.clone()), ..Default::default() },
                    ..Default::default()
                };
                program_icon(&card, 0., 0., 13., &process, INK);
            }
        })
    }

    fn program_icon_textures(ctx: &egui::Context) -> std::collections::HashMap<String, egui::TextureId> {
        ctx.tex_manager()
            .read()
            .allocated()
            .filter_map(|(&id, meta)| meta.name.strip_prefix("performance-icon-").map(|name| (name.to_owned(), id)))
            .collect()
    }

    #[test]
    fn performance_program_icons_evict_least_recently_used_textures() {
        let ctx = egui::Context::default();
        for index in 0..64 {
            draw_program_icons(&ctx, &[index]);
        }
        let original = program_icon_textures(&ctx);
        assert_eq!(original.len(), 64);
        let output = draw_program_icons(&ctx, &[0, 64]);
        let current = program_icon_textures(&ctx);
        assert_eq!(current.len(), 64);
        assert_eq!(current["app-0"], original["app-0"]);
        assert!(!current.contains_key("app-1"));
        assert!(output.textures_delta.free.contains(&original["app-1"]));
        assert!(current.contains_key("app-64"));
    }

    #[test]
    fn performance_program_icons_hold_evicted_drawn_textures_until_next_pass() {
        let ctx = egui::Context::default();
        let names: Vec<_> = (0..65).collect();
        let first = draw_program_icons(&ctx, &names);
        let used = program_icon_textures(&ctx);
        assert_eq!(used.len(), names.len());
        assert!(!first.textures_delta.free.contains(&used["app-0"]));
        let second = draw_program_icons(&ctx, &[]);
        assert!(second.textures_delta.free.contains(&used["app-0"]));
        assert_eq!(program_icon_textures(&ctx).len(), 64);
    }

    /// 可用 = 缓存 + 空闲，悬停、图例和左栏三处用的是同一组数，任何读数下都对得上。
    #[test]
    fn memory_cache_and_free_always_add_up_to_available() {
        let gb = 1u64 << 30;
        for (free, cache) in [(Some(gb), Some(9 * gb)), (Some(20 * gb), None), (None, Some(9 * gb)), (None, Some(gb)), (Some(0), None)] {
            let r = Reading { memory: Some((12 * gb, 16 * gb)), memory_free: free, memory_cache: cache, memory_kernel: Some(gb), ..Default::default() };
            let (parts, free) = memory_parts(&r);
            assert_eq!(parts[2].1 + free, 4 * gb, "缓存 {} + 空闲 {free} 应等于可用", parts[2].1);
            assert_eq!(parts[0].1 + parts[1].1, 12 * gb);
        }
    }
}
