//! Windows 桌面合成帧的辅助状态：拓扑变化稳定期 + 背景亮度采样。
//!
//! 现行液态玻璃抓屏走 `d3d11/wgc_capture.rs`（与主交换链同一个 D3D11 设备，
//! CopyResource 纯 GPU、无 CPU 读回）。本模块只保留两件仍被现行栈使用的能力：
//! 1. 显示器拓扑变化后的稳定期，避免切显示模式时抓到 DWM 过渡黑帧；
//! 2. 从抓屏纹理的小块区域读回亮度，决定液态玻璃深/浅材质。

#![cfg(windows)]

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::Instant;
use windows::Win32::Foundation::{BOOL, LPARAM, RECT};
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO,
};

/// 主题亮度两次采样之间的最小间隔。按时间而非按帧节流：无论帧率高低
/// （静止深休眠可低至个位数 fps），主题色滞后都不超过 500ms，且静止态不空转。
const THEME_SAMPLE_INTERVAL_MS: u64 = 500;
/// 展开瞬间前两次采样用更短间隔，之后回到 500ms；避免常驻高频读回。
const THEME_FAST_SAMPLE_INTERVAL_MS: u64 = 200;
/// GPU 分区降采样纹理：256×64，生成 mip 后从 level 4 读回 16×4=64 像素。
/// 不读 1×1：单个像素是整块在编码空间的平均，亮暗各半会被压成 128（luma≈0.216），
/// 既系统性偏暗又丢失抗离群点。读 16×4 保留空间分布，CPU 侧 trim+median 能还原
/// 「上半亮下半暗」这类聚集分布，读回量 64×4=256 字节，开销仍可忽略。
const THEME_REGION_W: u32 = 256;
const THEME_REGION_H: u32 = 64;
const THEME_REGION_MIPS: u32 = 9; // 256×64 → 128×32 → … → 2×1 → 1×1
const THEME_READBACK_MIP: u32 = 4; // 16×4
const THEME_READBACK_W: u32 = 16;
const THEME_READBACK_H: u32 = 4;
struct ThemeReduction {
    region: ID3D11Texture2D,
    region_srv: ID3D11ShaderResourceView,
    staging: ID3D11Texture2D,
}
static THEME_REDUCTION: Mutex<Option<ThemeReduction>> = Mutex::new(None);
/// 剩余的快速采样次数；只在用户主动展开时置 2。
static THEME_FAST_SAMPLES_LEFT: AtomicU32 = AtomicU32::new(0);
static THEME_RECT: Mutex<Option<(i32, i32, i32, i32)>> = Mutex::new(None);
/// 内容区（展开态下半部分）的采样框：和上缘分开，避免「上缘亮、内容暗」时被平均掉。
static THEME_CONTENT_RECT: Mutex<Option<(i32, i32, i32, i32)>> = Mutex::new(None);
static THEME_LUMA: AtomicU32 = AtomicU32::new(0x3f20_0000); // 0.625 相对亮度（≈sRGB 0.82），默认浅色
static THEME_LUMA_CONTENT: AtomicU32 = AtomicU32::new(0x3f20_0000);
/// OKLab 感知亮度（tone）：深/浅材质按它判断，WCAG luma 继续负责对比度校验。
static THEME_TONE: AtomicU32 = AtomicU32::new(0x3f20_0000);
static THEME_TONE_CONTENT: AtomicU32 = AtomicU32::new(0x3f20_0000);
/// 背景彩度与色相向量（chroma² 加权的圆均值，长度 0..1）。文字不跟着染色，
/// 只留作后续 fill/rim/highlight 的轻微 tint（社区 vibrancy 做法）。
static THEME_CHROMA: AtomicU32 = AtomicU32::new(0);
static THEME_HUE_X: AtomicU32 = AtomicU32::new(0x3f80_0000); // 1.0
static THEME_HUE_Y: AtomicU32 = AtomicU32::new(0);
/// 低于这个 sRGB 彩度的像素视为灰/压缩噪点，不参与色相统计。
const CHROMA_NOISE_FLOOR: f32 = 0.015;
/// 从浅到深的大幅突变待确认：连续两次采样都低才真正采纳，挡掉开机过渡暗帧。
static THEME_DARK_PENDING: AtomicBool = AtomicBool::new(false);
static THEME_DARK_PENDING_CONTENT: AtomicBool = AtomicBool::new(false);
static THEME_LAST_SAMPLE: Mutex<Option<Instant>> = Mutex::new(None);
/// 毫秒时间戳的进程级原点（OnceLock 保证只初始化一次，跨平台安全）。
static THEME_EPOCH: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
fn theme_epoch() -> Instant { *THEME_EPOCH.get_or_init(Instant::now) }

/// 纯判断：距上次采样是否已过 interval。用于把「按时间节流」逻辑单独单测，
/// 锁定「低帧率下延迟不放大、静止态不空转」。now/last 都是毫秒时间戳。
fn theme_sample_due(now_ms: u64, last_ms: Option<u64>, interval_ms: u64) -> bool {
    match last_ms {
        None => true,
        Some(last) => now_ms.saturating_sub(last) >= interval_ms,
    }
}

/// D3D11 渲染循环每帧设置主题采样框（相对抓屏缓冲坐标）；None 表示不采样。
pub fn set_theme_rect(rect: Option<(i32, i32, i32, i32)>) {
    if let Ok(mut g) = THEME_RECT.lock() { *g = rect; }
}
/// 上缘与内容区分别设置。内容区采样框单独存在，避免两区亮度差被平均掉。
pub fn set_theme_rects(top: Option<(i32, i32, i32, i32)>, content: Option<(i32, i32, i32, i32)>) {
    set_theme_rect(top);
    if let Ok(mut g) = THEME_CONTENT_RECT.lock() { *g = content; }
}
pub fn theme_luma_top() -> f32 { f32::from_bits(THEME_LUMA.load(Ordering::Relaxed)) }
pub fn theme_luma_content() -> f32 { f32::from_bits(THEME_LUMA_CONTENT.load(Ordering::Relaxed)) }
/// 请求下一帧立即采样：清掉节流时钟。展开瞬间调用，避免等满 500ms。
pub fn request_theme_sample() {
    if let Ok(mut last) = THEME_LAST_SAMPLE.lock() { *last = None; }
    THEME_FAST_SAMPLES_LEFT.store(2, Ordering::Relaxed);
}

/// 决定主题的最终亮度。
///
/// 两区亮度差小于 0.16 时取平均（和一整块采样差不多，但抗离群点）；
/// 差距明显时**内容区优先**——展开态下半部分才是文字/数据所在，
/// 上缘一小条亮区不该把整个主题拉成浅色、让暗背景上的内容看不清。
/// 这与 WCAG 的原则一致：对比度要按文字实际覆盖的局部背景评估。
pub(crate) fn effective_luma(top: f32, content: f32) -> f32 {
    // 0.16 相对亮度差 ≈ 跨过整个 0.23~0.39 滞回带，足以让主题翻转。
    const DIVERGENCE: f32 = 0.16;
    if (top - content).abs() >= DIVERGENCE { content } else { (top + content) * 0.5 }
}

/// 取最近一次采样到的背景亮度（f32 bits）。无采样时返回默认值，不影响调用方。
pub fn theme_luma() -> f32 { effective_luma(theme_luma_top(), theme_luma_content()) }

/// OKLab tone：深/浅材质用这个判断，口径和 WCAG luma 分开。
pub fn theme_tone_top() -> f32 { load_f32(&THEME_TONE) }
pub fn theme_tone_content() -> f32 { load_f32(&THEME_TONE_CONTENT) }
pub(crate) fn effective_tone(top: f32, content: f32) -> f32 {
    // OKLab 的对比度尺度比 WCAG 小，0.12 约等于 luma 路径的 0.16。
    const DIVERGENCE: f32 = 0.12;
    if (top - content).abs() >= DIVERGENCE { content } else { (top + content) * 0.5 }
}
pub fn theme_tone() -> f32 { effective_tone(theme_tone_top(), theme_tone_content()) }
/// (chroma, hue_x, hue_y)，色相向量长度表示统计置信度，供后续轻微 tint 使用。
pub fn theme_tint() -> (f32, f32, f32) {
    (load_f32(&THEME_CHROMA), load_f32(&THEME_HUE_X), load_f32(&THEME_HUE_Y))
}
/// 用壁纸文件亮度播种主题锚值（启动时调用，开机第一帧就不依赖抓屏）。
/// 入参是 `wallpaper::luma()` 的 sRGB 均值，转成 WCAG 相对亮度后再播种，口径与实时采样一致。
pub fn seed_theme_luma(v: f32) {
    let v = srgb_linear_f32(v.clamp(0.0, 1.0)).clamp(0.0, 1.0);
    THEME_LUMA.store(v.to_bits(), Ordering::Relaxed);
    THEME_LUMA_CONTENT.store(v.to_bits(), Ordering::Relaxed);
    // v 已经是 WCAG 相对亮度；逆 sRGB 变换回灰阶再取 OKLab tone，口径与实时采样一致。
    let srgb = if v <= 0.0031308 { 12.92 * v } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 };
    let gray = ((srgb.clamp(0.0, 1.0) * 255.0).round() as u8).clamp(0, 255);
    let tone = oklab_tone(gray, gray, gray);
    store_f32(&THEME_TONE, tone);
    store_f32(&THEME_TONE_CONTENT, tone);
    store_f32(&THEME_CHROMA, 0.0);
    store_f32(&THEME_HUE_X, 1.0);
    store_f32(&THEME_HUE_Y, 0.0);
}

/// D3D11 液态玻璃栈用：从抓屏纹理采样玻璃背后亮度，按时间节流（500ms）。
/// sx/sy = 抓屏缓冲在全屏帧里的原点；sw/sh = 全屏帧尺寸。失败/未到期静默返回。
pub fn sample_theme_luma_d3d11(
    device: &ID3D11Device, context: &ID3D11DeviceContext,
    src_tex: &ID3D11Texture2D, sx: i32, sy: i32, sw: i32, sh: i32,
) {
    let now = Instant::now();
    let fast_left = THEME_FAST_SAMPLES_LEFT.load(Ordering::Relaxed);
    let fast = fast_left > 0;
    // force 只留给快速窗口的第一次采样（request 置 2）：展开首帧最容易采到过渡帧，
    // 只信一次；第二次仍走常规两次确认。
    let force = fast_left == 2;
    let interval = if fast { THEME_FAST_SAMPLE_INTERVAL_MS } else { THEME_SAMPLE_INTERVAL_MS };
    let due = match THEME_LAST_SAMPLE.lock() {
        Ok(mut guard) => {
            let epoch = theme_epoch();
            let now_ms = now.duration_since(epoch).as_millis() as u64;
            let last_ms = (*guard).map(|t| t.duration_since(epoch).as_millis() as u64);
            if theme_sample_due(now_ms, last_ms, interval) {
                *guard = Some(now);
                true
            } else { false }
        }
        Err(_) => false,
    };
    if due {
        let sampled = sample_theme_luma(device, context, src_tex, sx, sy, sw, sh, force);
        // 矩形无效/Map 失败时不能消耗快速窗口，否则两次机会可能在零样本下用光。
        if sampled && fast { THEME_FAST_SAMPLES_LEFT.fetch_sub(1, Ordering::Relaxed); }
    }
}

/// 纯边界计算：把主题采样框 rect（相对抓屏缓冲坐标）换算成源 box（相对显示器帧）
/// 与读回尺寸 (left,top,right,bottom,rw,rh)。任何退化/越界/溢出都返回 None，
/// 调用方据此静默跳过。抽成不依赖 COM 的纯函数，专门单测「尺寸剧烈变化时绝不越界」。
/// - 源 box 固定为 GPU 降采样纹理尺寸（256×64），**不允许小于它**：
///   `CopySubresourceRegion` 没有 DstBox，源 box 小于 region 时目标只剩左上角一小块，
///   其余像素保留上一次采样（top/content 共用 region，就是另一分区）的旧数据，
///   随后的 `GenerateMips` 会把旧数据平均进读回值。框不足一整块时宁可跳过。
/// - 源 box 必须完整落在显示器帧 [0,sw)×[0,sh) 内，否则 CopySubresourceRegion 会失败；
/// - 全程用 i64 中间运算，极端 i32 坐标也不会溢出 panic（debug 构建尤其重要）。
fn theme_sample_box(
    rect: Option<(i32, i32, i32, i32)>, sx: i32, sy: i32, sw: i32, sh: i32,
) -> Option<(i32, i32, i32, i32, u32, u32)> {
    let (rx0, ry0, rx1, ry1) = rect?;
    if rx1 <= rx0 || ry1 <= ry0 { return None; }
    if sw <= 0 || sh <= 0 { return None; }
    let rw = THEME_REGION_W;
    let rh = THEME_REGION_H;
    let left = sx as i64 + rx0 as i64;
    let top = sy as i64 + ry0 as i64;
    let right = left + rw as i64;
    let bottom = top + rh as i64;
    if left < 0 || top < 0 || right > sw as i64 || bottom > sh as i64 { return None; }
    // 能走到这里说明 right<=sw<=i32::MAX 且 left>=0，安全收窄回 i32。
    Some((left as i32, top as i32, right as i32, bottom as i32, rw, rh))
}

/// 主题亮度要不要落盘：大幅「浅→深」突变要求连续两次采样都低才采纳。
/// `anchor` 是壁纸文件亮度（Some 时）：抓屏值与它差 >0.25 视为开机过渡帧/污染帧，
/// 直接拒绝——这是比"连续两次"更直接的判据，因为壁纸文件是稳定的真值来源。
/// 返回 (要写入的新亮度, 更新后的待确认标记)。仅测试直接调用；生产走 `_forced`。
#[cfg(test)]
pub(crate) fn theme_luma_commit(prev: f32, luma: f32, pending: bool, anchor: Option<f32>) -> (Option<f32>, bool) {
    theme_luma_commit_forced(prev, luma, pending, anchor, false)
}

/// `force=true` 用于用户主动展开后的内容区采样：这是真实窗口，不是开机过渡帧，
/// 第一个有效样本直接提交，不再等第二次确认。壁纸锚点校验仍然保留。
pub(crate) fn theme_luma_commit_forced(
    prev: f32, luma: f32, pending: bool, anchor: Option<f32>, force: bool,
) -> (Option<f32>, bool) {
    if anchor.is_some_and(|a| (luma - a).abs() > 0.25) {
        return (None, false);
    }
    if !force && prev - luma > 0.30 {
        if pending { (Some(luma), false) } else { (None, true) }
    } else {
        (Some(luma), false)
    }
}

fn srgb_linear_f32(s: f32) -> f32 {
    if s <= 0.04045 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) }
}
fn srgb_linear(v: u8) -> f32 { srgb_linear_f32(v as f32 / 255.0) }

/// WCAG 相对亮度：sRGB 线性化后按 Rec.709 权重，不再用 (R+G+B)/3 的 sRGB 均值。
pub(crate) fn relative_luma(r: u8, g: u8, b: u8) -> f32 {
    (0.2126 * srgb_linear(r) + 0.7152 * srgb_linear(g) + 0.0722 * srgb_linear(b)).clamp(0.0, 1.0)
}

#[derive(Clone, Copy, Default)]
struct ThemeSample {
    luma: f32,
    tone: f32,
    chroma: f32,
    hue_x: f32,
    hue_y: f32,
}

/// OKLab 的 L*：比 WCAG 相对亮度更贴近「这块背景看起来有多亮」。
/// 只用于深/浅材质判断；文字对比度仍用 WCAG luma。
pub(crate) fn oklab_tone(r: u8, g: u8, b: u8) -> f32 {
    let r = srgb_linear(r) as f64;
    let g = srgb_linear(g) as f64;
    let b = srgb_linear(b) as f64;
    let l = (0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b).cbrt();
    let m = (0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b).cbrt();
    let s = (0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b).cbrt();
    (0.2104542553 * l + 0.7936177850 * m - 0.0040720468 * s).clamp(0.0, 1.0) as f32
}

/// sRGB 色相角（弧度）+ 彩度。低彩度/暗部噪点返回 0 权重，避免玻璃被噪点带偏。
fn chroma_hue(r: u8, g: u8, b: u8) -> (f32, f32, f32) {
    let (r, g, b) = (r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0);
    let mx = r.max(g).max(b);
    let mn = r.min(g).min(b);
    let c = mx - mn;
    if c < CHROMA_NOISE_FLOOR || mx < 0.08 { return (c, 0.0, 0.0); }
    let h = if mx == r { (g - b) / c }
            else if mx == g { 2.0 + (b - r) / c }
            else { 4.0 + (r - g) / c };
    let angle = h * std::f32::consts::FRAC_PI_3;
    (c, angle.cos(), angle.sin())
}

fn store_f32(atomic: &AtomicU32, value: f32) { atomic.store(value.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed); }
fn load_f32(atomic: &AtomicU32) -> f32 { f32::from_bits(atomic.load(Ordering::Relaxed)) }

/// 10%~90% 截尾后取中位数。算术平均会被一小块高亮窗口拉高，
/// 中位数对这种离群点不敏感，更适合判断「文字背后到底是什么底色」。
/// 用 `select_nth_unstable_by` 只定位分位点（O(n)），不做整数组排序（O(n log n)）。
pub(crate) fn trimmed_median(mut values: Vec<f32>) -> f32 {
    if values.is_empty() { return 0.625; }
    let n = values.len();
    let lo = n / 10;
    let hi = n - lo;
    let span = hi - lo;
    if span == 1 { return values[lo].clamp(0.0, 1.0); }
    let mid = lo + span / 2;
    let cmp = |a: &f32, b: &f32| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal);
    let v = if span % 2 == 0 {
        *values.select_nth_unstable_by(mid, cmp).1
    } else {
        // 偶数个样本要中间两位的平均：先定第 mid+1 小，再在前 mid+1 个里定第 mid 小。
        values.select_nth_unstable_by(mid + 1, cmp);
        let lower = *values[..=mid].select_nth_unstable_by(mid, cmp).1;
        let upper = values[mid + 1];
        (lower + upper) * 0.5
    };
    v.clamp(0.0, 1.0)
}

/// 确保 GPU 降采样资源存在：一张 256×64 带 mip 的纹理 + 16×4 staging。
/// 只在首次采样时创建，之后复用；失败静默，主题回退到壁纸锚值。
fn ensure_theme_reduction(device: &ID3D11Device) -> Option<ThemeReduction> {
    if let Ok(guard) = THEME_REDUCTION.lock() {
        if let Some(existing) = guard.as_ref() {
            return Some(ThemeReduction {
                region: existing.region.clone(),
                region_srv: existing.region_srv.clone(),
                staging: existing.staging.clone(),
            });
        }
    }
    unsafe {
        let mut region = None;
        let desc = D3D11_TEXTURE2D_DESC {
            Width: THEME_REGION_W, Height: THEME_REGION_H, MipLevels: THEME_REGION_MIPS,
            ArraySize: 1, Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: (D3D11_BIND_SHADER_RESOURCE.0 | D3D11_BIND_RENDER_TARGET.0) as u32,
            // 没有 GENERATE_MIPS 时 GenerateMips 静默失败：1×1 级一直是黑，
            // 主题采样读回全 0，自动模式永久浅色。这行是必须的。
            CPUAccessFlags: 0, MiscFlags: D3D11_RESOURCE_MISC_GENERATE_MIPS.0 as u32,
        };
        if device.CreateTexture2D(&desc, None, Some(&mut region)).is_err() { return None; }
        let region = region?;
        let mut region_srv = None;
        if device.CreateShaderResourceView(&region, None, Some(&mut region_srv)).is_err() { return None; }
        let mut staging = None;
        let sdesc = D3D11_TEXTURE2D_DESC {
            Width: THEME_READBACK_W, Height: THEME_READBACK_H, MipLevels: 1, ArraySize: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: D3D11_USAGE_STAGING, BindFlags: 0,
            CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32, MiscFlags: 0,
        };
        if device.CreateTexture2D(&sdesc, None, Some(&mut staging)).is_err() { return None; }
        let built = ThemeReduction { region, region_srv: region_srv?, staging: staging? };
        if let Ok(mut guard) = THEME_REDUCTION.lock() {
            if guard.is_none() {
                *guard = Some(ThemeReduction {
                    region: built.region.clone(),
                    region_srv: built.region_srv.clone(),
                    staging: built.staging.clone(),
                });
            }
        }
        Some(built)
    }
}

/// GPU 侧把一个采样框降到 16×4（mip level 4），CPU 读 64 像素后逐像素线性化 + 截尾中位数。
/// 读 1×1 会让「亮暗各半」在编码空间被压成 128（luma≈0.216），既偏暗又丢抗离群点；
/// 读 16×4 保留空间分布，trim+median 恢复原来的鲁棒口径，读回量仅 256 字节。
fn sample_rect_reduced(
    _device: &ID3D11Device, context: &ID3D11DeviceContext, red: &ThemeReduction,
    src_tex: &ID3D11Texture2D, sx: i32, sy: i32, sw: i32, sh: i32,
    rect: Option<(i32, i32, i32, i32)>,
) -> Option<ThemeSample> {
    let (left, top, right, bottom, _rw, _rh) = theme_sample_box(rect, sx, sy, sw, sh)?;
    let box_src = D3D11_BOX {
        left: left as u32, top: top as u32, front: 0,
        right: right as u32, bottom: bottom as u32, back: 1,
    };
    unsafe {
        // 源 box 恒为 256×64，整块覆盖 region level 0，不会留下旧像素。
        context.CopySubresourceRegion(&red.region, 0, 0, 0, 0, src_tex, 0, Some(&box_src));
        context.GenerateMips(&red.region_srv);
        let mip = D3D11_BOX {
            left: 0, top: 0, front: 0,
            right: THEME_READBACK_W as u32, bottom: THEME_READBACK_H as u32, back: 1,
        };
        context.CopySubresourceRegion(
            &red.staging, 0, 0, 0, 0, &red.region, THEME_READBACK_MIP, Some(&mip),
        );
        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        if context.Map(&red.staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped)).is_err() { return None; }
        // 异常路径：pData 为空说明驱动没给有效映射，绝不能当全黑样本提交（会把主题误判成深色）。
        if mapped.pData.is_null() {
            let _ = context.Unmap(&red.staging, 0);
            return None;
        }
        let ptr = mapped.pData as *const u8;
        let pitch = mapped.RowPitch as usize;
        let row_bytes = THEME_READBACK_W as usize * 4;
        let mut values = Vec::with_capacity((THEME_READBACK_W * THEME_READBACK_H) as usize);
        let mut tones = Vec::with_capacity(values.capacity());
        let mut chromas = Vec::with_capacity(values.capacity());
        let mut hue_x = 0.0f32;
        let mut hue_y = 0.0f32;
        let mut hue_weight = 0.0f32;
        // staging 的 RowPitch 通常 >= row_bytes（有对齐填充），必须按 pitch 逐行读。
        if pitch >= row_bytes {
            for y in 0..THEME_READBACK_H as usize {
                let row = std::slice::from_raw_parts(ptr.add(y * pitch), row_bytes);
                for x in 0..THEME_READBACK_W as usize {
                    let i = x * 4;
                    let (r, g, b) = (row[i + 2], row[i + 1], row[i]); // BGRA
                    values.push(relative_luma(r, g, b));
                    tones.push(oklab_tone(r, g, b));
                    let (c, hx, hy) = chroma_hue(r, g, b);
                    chromas.push(c);
                    let w = c * c;
                    hue_x += hx * w;
                    hue_y += hy * w;
                    hue_weight += w;
                }
            }
        }
        let _ = context.Unmap(&red.staging, 0);
        if values.is_empty() { return None; }
        let (hue_x, hue_y) = if hue_weight > 0.0 {
            (hue_x / hue_weight, hue_y / hue_weight)
        } else { (0.0, 0.0) };
        Some(ThemeSample {
            luma: trimmed_median(values),
            tone: trimmed_median(tones),
            chroma: trimmed_median(chromas),
            hue_x, hue_y,
        })
    }
}

/// 从干净 WGC 帧里分别采「玻璃上缘」和「内容区」，写两个 THEME_LUMA。
/// 全部失败路径静默——主题色只是视觉微调，绝不能影响主渲染或导致崩溃。
/// 返回是否有任一区域真正读回有效样本（矩形有效 + 64 像素采样成功）。
/// 调用方只在 true 时递减快速采样计数——失败路径不该消耗掉快速窗口。
fn sample_theme_luma(
    device: &ID3D11Device, context: &ID3D11DeviceContext,
    src_tex: &ID3D11Texture2D, sx: i32, sy: i32, sw: i32, sh: i32, force: bool,
) -> bool {
    let top_rect = THEME_RECT.lock().ok().and_then(|g| *g);
    let content_rect = THEME_CONTENT_RECT.lock().ok().and_then(|g| *g);
    let Some(red) = ensure_theme_reduction(device) else { return false; };
    let mut sampled = false;
    // 上缘用壁纸锚点挡掉开机过渡暗帧；内容区常有真实的深色窗口，不能用壁纸锚点判假。
    let anchor = crate::wallpaper::luma().map(srgb_linear_f32);
    for (name, rect, prev_atomic, tone_atomic, pending_atomic, region_anchor, force) in [
        // force 只给内容区、且只在快速窗口的第一次：展开动画第一帧的过渡帧风险最大，
        // 第二次仍走常规两次确认，避免整段动画里的中间态被直接采纳。
        ("top", top_rect, &THEME_LUMA, &THEME_TONE, &THEME_DARK_PENDING, anchor, false),
        ("content", content_rect, &THEME_LUMA_CONTENT, &THEME_TONE_CONTENT,
         &THEME_DARK_PENDING_CONTENT, None, force),
    ] {
        let Some(sample) = sample_rect_reduced(device, context, &red, src_tex, sx, sy, sw, sh, rect) else { continue; };
        sampled = true;
        let prev = f32::from_bits(prev_atomic.load(Ordering::Relaxed));
        let pending = pending_atomic.load(Ordering::Relaxed);
        let (commit, new_pending) = theme_luma_commit_forced(prev, sample.luma, pending, region_anchor, force);
        if let Some(v) = commit {
            prev_atomic.store(v.to_bits(), Ordering::Relaxed);
            store_f32(tone_atomic, sample.tone);
        }
        pending_atomic.store(new_pending, Ordering::Relaxed);
        // 高频主题日志默认关闭：每 500ms 两行长期写盘。排查主题问题时设
        // DAOZAI_THEME_LOG=1 打开，避免常驻 I/O。
        if std::env::var_os("DAOZAI_THEME_LOG").is_some() {
            log(&format!(
                "theme: {} luma={:.3} tone={:.3} prev={:.3} commit={} pending={} force={} effective_tone={:.3}",
                name, sample.luma, sample.tone, prev, commit.is_some(), new_pending, force,
                effective_tone(load_f32(&THEME_TONE), load_f32(&THEME_TONE_CONTENT)),
            ));
        }
        // 内容区后写，和 effective_luma「内容优先」的口径一致；没有内容区时留下上缘色。
        store_f32(&THEME_CHROMA, sample.chroma);
        store_f32(&THEME_HUE_X, sample.hue_x);
        store_f32(&THEME_HUE_Y, sample.hue_y);
    }
    sampled
}

pub fn log(msg: &str) {
    use std::io::Write;
    let dir = crate::model::config_dir().join("diagnostics");
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join("liquid-glass.log");
    if std::fs::metadata(&path).is_ok_and(|m| m.len() > 256 * 1024) {
        let _ = std::fs::write(&path, b"");
    }
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(f, "{}", msg);
    }
}

/// 当前 WGC 会话绑定的拓扑签名；变化后立即登记稳定期。
static TOPO_SIG: AtomicU64 = AtomicU64::new(0);
/// 拓扑变化代数（单调递增）。D3D11 抓屏栈据此判断「当前 WGC 会话/背景纹理已过期，
/// 必须重建」——换分辨率/换显示模式后 item.Size() 和主屏 HMONITOR 都会变，
/// 旧会话继续 CopyResource 到旧尺寸纹理会静默失败，表现为玻璃永久定格。
static TOPO_EPOCH: AtomicU64 = AtomicU64::new(0);
/// 拓扑变化后的稳定期：这段时间内液态玻璃回退纯色，不抓过渡帧。
static SETTLE_UNTIL: Mutex<Option<std::time::Instant>> = Mutex::new(None);
/// 拓扑查询降频计数器：EnumDisplayMonitors 不便宜，约每 100ms 查一次足够。
static TOPO_TICK: AtomicU64 = AtomicU64::new(0);
/// 切换显示模式后等待桌面稳定的时长，固定 1000ms（原先的自学习逻辑已移除：
/// 学习值全局共享，快机器学出的 400ms 不够慢机器/复制模式的重构动画用）。
const SETTLE_MS: u64 = 1000;

/// 收集各显示器 rect 的回调（EnumDisplayMonitors 要求 C 调用约定）。
unsafe extern "system" fn collect_monitor(
    monitor: HMONITOR,
    _hdc: HDC,
    _rect: *mut RECT,
    data: LPARAM,
) -> BOOL {
    let out = &mut *(data.0 as *mut Vec<(i32, i32, i32, i32)>);
    let mut info = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    if GetMonitorInfoW(monitor, &mut info).as_bool() {
        let (l, t, r, b) = (
            info.rcMonitor.left,
            info.rcMonitor.top,
            info.rcMonitor.right,
            info.rcMonitor.bottom,
        );
        out.push((l, t, r - l, b - t));
    }
    BOOL(1)
}

/// 整个桌面的拓扑签名：所有显示器 rect 排序后做 FNV。显示器增减、位置或分辨率
/// 变化都会改变签名；单块屏内部的窗口变化不会。
fn desktop_signature() -> u64 {
    let mut rects: Vec<(i32, i32, i32, i32)> = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(
            None,
            None,
            Some(collect_monitor),
            LPARAM(&mut rects as *mut _ as isize),
        );
    }
    if rects.is_empty() {
        return 0;
    }
    rects.sort_unstable();
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for (l, t, w, hh) in rects {
        for v in [l, t, w, hh] {
            h ^= v as u32 as u64;
            h = h.wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
    h
}

/// 当前显示器 rect 的文字描述（仅诊断日志用）。
fn monitor_rects_desc() -> String {
    let mut rects: Vec<(i32, i32, i32, i32)> = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(
            None,
            None,
            Some(collect_monitor),
            LPARAM(&mut rects as *mut _ as isize),
        );
    }
    rects.sort_unstable();
    rects
        .iter()
        .map(|(l, t, w, h)| format!("({},{} {}x{})", l, t, w, h))
        .collect::<Vec<_>>()
        .join(" ")
}

/// 检测桌面拓扑是否刚变过（每约 100ms 实查一次，其余帧返回 false）。
/// 调用方：`App::frame` 在液态皮肤下每帧调用；收起态也要检测，否则只在
/// 展开抓屏时检测会整段错过显示模式切换。
pub fn poll_topology() -> bool {
    if TOPO_TICK.fetch_add(1, Ordering::Relaxed) % 6 != 0 {
        return false;
    }
    let sig = desktop_signature();
    if sig == 0 {
        return false;
    }
    let previous = TOPO_SIG.swap(sig, Ordering::Relaxed);
    let changed = previous != 0 && previous != sig;
    if previous == 0 || changed {
        log(&format!("desktop: sig={:016x} rects={}", sig, monitor_rects_desc()));
    }
    if changed {
        // 必须在检测到变化时就登记稳定期，不能等抓屏路径：用户切显示模式时
        // 岛仔通常是收起态，抓到中间态会让玻璃永久发黑。
        *SETTLE_UNTIL.lock().unwrap_or_else(|e| e.into_inner()) =
            Some(std::time::Instant::now() + std::time::Duration::from_millis(SETTLE_MS));
        // 递增代数：D3D11 抓屏栈据此重建 WGC 会话 + 背景纹理。顺序上先 bump epoch
        // 再登记稳定期，抓屏栈读到的新 epoch 会让它丢掉旧会话、等稳定期过再抓新帧。
        TOPO_EPOCH.fetch_add(1, Ordering::SeqCst);
        log(&format!("desktop: 显示器拓扑变化 epoch={}，等待 {}ms 稳定后重建抓屏会话并重抓背景",
                     TOPO_EPOCH.load(Ordering::Relaxed), SETTLE_MS));
    }
    changed
}

/// 当前拓扑代数。D3D11 抓屏栈记录自己会话创建时的代数，不等就重建。
pub fn topo_epoch() -> u64 { TOPO_EPOCH.load(Ordering::SeqCst) }

/// 桌面拓扑刚变过、还在等 DWM 稳定：这段时间内**既不抓屏也不重建底片**。
/// 液态皮肤在 `paint_body` 里据此临时回退纯色，比继续用旧画面花掉要好。
pub fn settling() -> bool {
    SETTLE_UNTIL
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .is_some_and(|t| std::time::Instant::now() < t)
}

// ===== 单测：锁定主题取样边界逻辑，确保尺寸变化时绝不越界 =====
#[cfg(test)]
mod theme_sample_tests {
    use super::{theme_sample_box, theme_sample_due, theme_luma_commit, theme_luma_commit_forced, THEME_REGION_W, THEME_REGION_H, THEME_SAMPLE_INTERVAL_MS};
    use super::{chroma_hue, effective_luma, effective_tone, oklab_tone, relative_luma, trimmed_median};

    #[test]
    fn relative_luma_is_perceptual_and_rec709_weighted(){
        assert!(relative_luma(255,255,255)>0.999);
        assert!(relative_luma(0,0,0)<0.001);
        let (red,green,blue)=(relative_luma(255,0,0),relative_luma(0,255,0),relative_luma(0,0,255));
        assert!(green>red*3.0 && green>blue*4.0,"绿色权重 0.7152 必须占主导：{red}/{green}/{blue}");
        assert!((relative_luma(128,128,128)-0.216).abs()<0.01,"sRGB 128 线性化后约 0.216");
    }

    #[test]
    fn oklab_tone_and_chroma_hue_are_perceptual(){
        assert!(oklab_tone(0,0,0)<0.001);
        assert!(oklab_tone(255,255,255)>0.999);
        assert!(oklab_tone(170,170,170)>0.60,"OKLab L* 高于 WCAG luma：{:?}",oklab_tone(170,170,170));
        let (c,hx,hy)=chroma_hue(200,40,40);
        assert!(c>0.5,"红色应有高彩度：{c}");
        assert!(hx*hx+hy*hy>0.98,"单位色相向量：{hx}/{hy}");
        assert_eq!(chroma_hue(40,40,40).1,0.0,"低彩度灰不参与色相统计");
        assert_eq!(effective_tone(0.9,0.2),0.2,"上亮下暗仍让内容区优先");
        assert!((effective_tone(0.7,0.65)-0.675).abs()<1e-6);
    }

    #[test]
    fn trimmed_median_resists_small_bright_or_dark_patches(){
        let mut bright=vec![0.2;90]; bright.extend(vec![1.0;10]);
        assert!(trimmed_median(bright)<0.25,"10% 高亮块不该把整块亮度拉高");
        let mut dark=vec![0.8;90]; dark.extend(vec![0.0;10]);
        assert!(trimmed_median(dark)>0.75,"10% 暗块同样不该拉低");
    }

    #[test]
    fn effective_luma_prefers_content_when_regions_diverge(){
        assert_eq!(effective_luma(0.9,0.2),0.2,"上亮下暗：内容区优先，不能让亮上缘把主题拉浅");
        assert_eq!(effective_luma(0.2,0.9),0.9,"上暗下亮：内容区优先");
        assert!((effective_luma(0.6,0.5)-0.55).abs()<1e-6,"差异小于阈值取平均，行为与整块采样一致");
        assert_eq!(effective_luma(0.39,0.20),0.20,"跨过滞回带的差异就让内容区优先");
    }

    #[test]
    fn startup_transition_dark_frame_is_not_adopted_immediately(){
        // 没有壁纸锚点时走连续两次确认
        assert_eq!(theme_luma_commit(0.85,0.2,false,None),(None,true));
        assert_eq!(theme_luma_commit(0.85,0.2,true,None),(Some(0.2),false));
        assert_eq!(theme_luma_commit(0.85,0.7,false,None),(Some(0.7),false));
        assert_eq!(theme_luma_commit(0.2,0.8,false,None),(Some(0.8),false));
        assert_eq!(theme_luma_commit(0.85,0.83,true,None),(Some(0.83),false));
    }
    #[test]
    fn wallpaper_anchor_blocks_transition_dark_frame(){
        // 壁纸是浅色 0.9，抓屏采到 0.2（开机过渡帧）→ 直接拒绝，不进待确认
        assert_eq!(theme_luma_commit(0.85,0.2,false,Some(0.9)),(None,false));
        // 差 0.04（正常采样区间差异）→ 采纳
        assert_eq!(theme_luma_commit(0.85,0.86,false,Some(0.9)),(Some(0.86),false));
        // 真深色壁纸 0.15，抓屏采到 0.18 → 锚点一致；prev 已接近(0.17)，平滑采纳
        assert_eq!(theme_luma_commit(0.17,0.18,false,Some(0.15)),(Some(0.18),false));
        // prev 仍是旧浅色时，深色壁纸也要连续两次确认（防过渡帧）
        assert_eq!(theme_luma_commit(0.85,0.18,false,Some(0.15)),(None,true));
        assert_eq!(theme_luma_commit(0.85,0.18,true,Some(0.15)),(Some(0.18),false));
        // 恰好 0.25 边界 → 采纳（严格大于才拒绝）
        assert_eq!(theme_luma_commit(0.85,0.65,false,Some(0.9)),(Some(0.65),false));
    }

    // 按时间节流的纯判断：从未采过立即采；未到间隔不采；到间隔采。
    #[test]
    fn forced_content_commit_accepts_first_dark_sample() {
        // 用户主动展开后的内容区采样是真实窗口，首个大幅变暗直接提交；
        // 常规采样仍保留连续两次确认，避免开机过渡黑帧。
        assert_eq!(theme_luma_commit_forced(0.85, 0.18, false, None, true), (Some(0.18), false));
        assert_eq!(theme_luma_commit_forced(0.85, 0.18, false, None, false), (None, true));
    }

    #[test]
    fn theme_sample_due_respects_interval() {
        let iv = THEME_SAMPLE_INTERVAL_MS;
        assert!(theme_sample_due(1000, None, iv), "首次应立即采样");
        assert!(!theme_sample_due(1499, Some(1000), iv), "间隔未满 500ms 不采");
        assert!(theme_sample_due(1500, Some(1000), iv), "正好 500ms 应采样");
        assert!(theme_sample_due(9999, Some(1000), iv), "远超间隔应采样");
    }

    // 低帧率场景：帧数少不该拖慢主题响应——只看时间是否到期。
    #[test]
    fn theme_sample_due_is_frame_rate_independent() {
        // 假设 5fps：200ms 一帧，累计 500ms 才 3 帧。关键是时间到就采，与帧数无关。
        let iv = THEME_SAMPLE_INTERVAL_MS;
        assert!(!theme_sample_due(400, Some(0), iv), "5fps 第 2 帧 400ms 未到期");
        assert!(theme_sample_due(600, Some(0), iv), "5fps 第 3 帧 600ms 已到期，立即采样");
        // 时间倒退（系统时钟回拨）时用 saturating_sub 兜底，不会误判成到期。
        assert!(!theme_sample_due(100, Some(500), iv), "时钟回拨不应触发采样");
    }

    // 正常情况：采样框完整落在显示器帧内，源 box 固定 256×64（不用 rect 的宽高）。
    #[test]
    fn theme_sample_box_normal_within_frame() {
        // rect=(10,20)-(110,80)，抓屏原点(0,0)，显示器 1920x1080
        assert_eq!(
            theme_sample_box(Some((10, 20, 110, 80)), 0, 0, 1920, 1080),
            Some((10, 20, 10 + THEME_REGION_W as i32, 20 + THEME_REGION_H as i32,
                  THEME_REGION_W, THEME_REGION_H))
        );
    }

    // 抓屏原点非零（多显示器，主屏在右）：源 box 要叠加 sx/sy 偏移。
    #[test]
    fn theme_sample_box_respects_capture_origin() {
        // 抓屏原点 sx=100,sy=50；rect 起点(10,20) → box 起点(110,70)，固定 256×64。
        assert_eq!(
            theme_sample_box(Some((10, 20, 60, 40)), 100, 50, 1920, 1080),
            Some((110, 70, 110 + THEME_REGION_W as i32, 70 + THEME_REGION_H as i32,
                  THEME_REGION_W, THEME_REGION_H))
        );
    }

    // 源 box 固定 256×64，不随 rect 宽高伸缩——这是消除陈旧像素污染的关键：
    // 小于 region 的 box 会在 level 0 留下旧数据，GenerateMips 会把它们平均进读回值。
    #[test]
    fn theme_sample_box_always_full_region() {
        let huge = (0, 0, THEME_REGION_W as i32 * 3, THEME_REGION_H as i32 * 3);
        let got = theme_sample_box(Some(huge), 0, 0, 100000, 100000);
        let (l, t, r, b, rw, rh) = got.expect("宽高远超上限仍应有效");
        assert_eq!(rw, THEME_REGION_W);
        assert_eq!(rh, THEME_REGION_H);
        assert_eq!(r - l, THEME_REGION_W as i32, "源 box 恒为 256 宽");
        assert_eq!(b - t, THEME_REGION_H as i32, "源 box 恒为 64 高");
    }

    // 小框不足以覆盖整个 region：必须拒绝，而不是只拷一部分留下旧像素。
    #[test]
    fn theme_sample_box_rejects_box_smaller_than_region() {
        // 起点(1900,1000)，固定 256×64 → right=2156>1920、bottom=1064≤1080，越界拒绝。
        assert_eq!(theme_sample_box(Some((1900, 1000, 1901, 1001)), 0, 0, 1920, 1080), None);
        // 起点 y=1030 → bottom=1094>1080 拒绝。
        assert_eq!(theme_sample_box(Some((10, 1030, 11, 1031)), 0, 0, 1920, 1080), None);
    }

    // 源 box 右下越出显示器帧 → 必须拒绝（CopySubresourceRegion 会失败）。
    #[test]
    fn theme_sample_box_rejects_out_of_frame() {
        // 这里用「夹取后仍越界」的坐标：
        // 起点 1700 + 夹取后的 256 = 1956 > sw=1920
        assert_eq!(theme_sample_box(Some((1700, 10, 3000, 60)), 0, 0, 1920, 1080), None);
        // 起点 y=1030 + 夹取后的 64 = 1094 > sh=1080
        assert_eq!(theme_sample_box(Some((10, 1030, 60, 3000)), 0, 0, 1920, 1080), None);
        // 叠加非零原点后越界：sx=1900 + left=10 + 宽50 = 1960 > 1920
        assert_eq!(theme_sample_box(Some((10, 10, 60, 60)), 1900, 0, 1920, 1080), None);
    }

    // 负坐标：源 box 左上越出显示器帧 → 拒绝。
    #[test]
    fn theme_sample_box_rejects_negative_origin() {
        assert_eq!(theme_sample_box(Some((-5, 10, 40, 60)), 0, 0, 1920, 1080), None);
        assert_eq!(theme_sample_box(Some((10, -5, 40, 60)), 0, 0, 1920, 1080), None);
    }

    // 退化/非法矩形与非法显示器尺寸 → 拒绝。
    #[test]
    fn theme_sample_box_rejects_degenerate_and_invalid_frame() {
        assert_eq!(theme_sample_box(None, 0, 0, 1920, 1080), None);
        assert_eq!(theme_sample_box(Some((10, 10, 10, 60)), 0, 0, 1920, 1080), None); // 宽=0
        assert_eq!(theme_sample_box(Some((10, 10, 60, 10)), 0, 0, 1920, 1080), None); // 高=0
        assert_eq!(theme_sample_box(Some((60, 60, 10, 10)), 0, 0, 1920, 1080), None); // 翻转
        assert_eq!(theme_sample_box(Some((10, 10, 60, 60)), 0, 0, 0, 0), None);       // 空显示器
        assert_eq!(theme_sample_box(Some((10, 10, 60, 60)), 0, 0, -1920, 1080), None); // 负尺寸
    }

    // 极端 i32 坐标：全程 i64 中间运算，绝不溢出 panic（debug 构建也会过）。
    #[test]
    fn theme_sample_box_never_overflows() {
        // rx1-rx0 接近 i32 上限；斜杠坐标取 i32 极值。
        assert_eq!(
            theme_sample_box(Some((i32::MIN, i32::MIN, i32::MAX, i32::MAX)), 0, 0, 1920, 1080),
            None
        );
        // 抓屏原点为极值，与采样框相加不会 wrap 成"看似合法"的小坐标。
        assert_eq!(
            theme_sample_box(Some((1, 1, 50, 50)), i32::MAX, i32::MAX, 1920, 1080),
            None
        );
        assert_eq!(
            theme_sample_box(Some((1, 1, 50, 50)), i32::MIN, i32::MIN, 1920, 1080),
            None
        );
    }

    // 紧贴边界：固定 256×64 的源 box 右上角刚好等于显示器帧尺寸时合法。
    #[test]
    fn theme_sample_box_allows_exact_edge() {
        assert_eq!(
            theme_sample_box(Some((1664, 1016, 1920, 1080)), 0, 0, 1920, 1080),
            Some((1664, 1016, 1920, 1080, THEME_REGION_W, THEME_REGION_H))
        );
    }

    // 属性式扫描：在多种显示器尺寸下，只要返回 Some，保证 rw/rh 不超上限、
    // box 落在帧内、且 w==rw/h==rh ——覆盖"尺寸频繁变化"的连续取值。
    #[test]
    fn theme_sample_box_invariant_across_sizes() {
        for sw in [640, 1280, 1920, 2560, 3840] {
            for sh in [480, 720, 1080, 1440, 2160] {
                for (rx0, ry0) in [(0, 0), (7, 13), (100, 200)] {
                    for (w, h) in [(50, 30), (1000, 400), (5000, 3000)] {
                        let rect = (rx0, ry0, rx0 + w, ry0 + h);
                        if let Some((l, t, r, b, rw, rh)) =
                            theme_sample_box(Some(rect), 0, 0, sw, sh)
                        {
                            assert!(rw <= THEME_REGION_W && rh <= THEME_REGION_H);
                            assert!(l >= 0 && t >= 0 && r <= sw && b <= sh);
                            assert_eq!(r - l, rw as i32);
                            assert_eq!(b - t, rh as i32);
                            assert!((rw as usize) * 4 <= THEME_REGION_W as usize * 4);
                        }
                    }
                }
            }
        }
    }
}
