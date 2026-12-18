//! Migration stub for the egui 0.35 + winit + egui-directx11 (D3D11) stack.
//!
//! The original `gpu_glass.rs` is a WGSL/eframe-wgpu 0.31 paint callback. In the
//! new stack the liquid-glass optics are drawn by the HLSL layer in the D3D11
//! render loop (see egui-directx11 shaders/glass.hlsl), so this module keeps only
//! the data-shaped API that the rest of the app references, with inert bodies.
//! This lets the UI code compile against egui 0.35 before the render layer is
//! fully wired up.

use eframe::egui::Rect;

pub const MAX_CTL: usize = 32;

#[derive(Clone, Copy)]
pub struct Ctl {
    pub rect: Rect,
    pub radius: f32,
    pub mag: f32,
    pub refract: f32,
    /// 材质样式: 0=普通, 1=分栏容器(暗), 2=分栏指示器(亮),
    /// 3=喝水按钮(蓝透玻璃), 4=起身按钮(绿透玻璃)。传给 shader 做层次区分。
    pub style: u8,
    /// 透镜透明度。翻页旧页用它跟随淡出；常驻控件恒为 1。
    pub alpha: f32,
    /// 材质 Frame 用的控件状态：角色编号（协议附录）、悬停 0..1、按下 0..1、当前缩放。
    pub role: u32,
    pub hover: f32,
    pub press: f32,
    pub scale: f32,
}
impl Ctl {
    const fn none() -> Self { Self { rect: Rect::ZERO, radius: 0.0, mag: 1.0, refract: 1.0, style: 0, alpha: 0.0, role: 0, hover: 0.0, press: 0.0, scale: 1.0 } }
}
impl Default for Ctl {
    fn default() -> Self { Self::none() }
}

/// 融球水滴搜索的 shader 参数：xy=中心(capture px,顶原点), zw=半宽半高；
/// k=融合半径, anchor_y=岛体上沿锚点 y, on=开关。app 每帧写，runtime 读进 uniform。
static METABALL: std::sync::Mutex<([f32; 4], [f32; 4])> =
    std::sync::Mutex::new(([0.0; 4], [0.0; 4]));

pub fn set_metaball(cx: f32, cy: f32, hw: f32, hh: f32, k: f32, anchor_y: f32, on: bool) {
    if let Ok(mut g) = METABALL.lock() {
        g.0 = [cx, cy, hw, hh];
        g.1 = [k, anchor_y, if on { 1.0 } else { 0.0 }, 0.0];
    }
}

pub fn metaball_snapshot() -> ([f32; 4], [f32; 4]) {
    METABALL.lock().map(|g| *g).unwrap_or(([0.0; 4], [0.0; 4]))
}

/// 湖面水波皮肤的点击落水槽位（最多 4 滴）：xy=点击点（岛体局部逻辑点，相对中心、y 向上），
/// t0=落下时刻（与 shader 的 `meta2.w * meta2.x` 同一时间基准），amp=强度（0 表示空槽）。
#[derive(Clone, Copy, Default)]
pub struct RippleDrop {
    pub x: f32,
    pub y: f32,
    pub t0: f32,
    pub amp: f32,
}

static RIPPLE_DROPS: std::sync::Mutex<([RippleDrop; 4], usize)> =
    std::sync::Mutex::new(([RippleDrop { x: 0.0, y: 0.0, t0: 0.0, amp: 0.0 }; 4], 0));

/// 记录一次点击落水；新滴放最前，超过 4 滴挤掉最旧的。
pub fn push_ripple_drop(x: f32, y: f32, t0: f32, amp: f32) {
    if let Ok(mut g) = RIPPLE_DROPS.lock() {
        for i in (1..4).rev() {
            g.0[i] = g.0[i - 1];
        }
        g.0[0] = RippleDrop { x, y, t0, amp };
        g.1 = (g.1 + 1).min(4);
    }
}

/// 收起 / 切走皮肤时清空落水，避免残留涟漪下次切回时突然出现。
pub fn clear_ripple_drops() {
    if let Ok(mut g) = RIPPLE_DROPS.lock() {
        g.0 = [RippleDrop::default(); 4];
        g.1 = 0;
    }
}

/// runtime 每帧打包成 4 个 vec4（misc/meta/look/tint）交给湖面着色器。
pub fn ripple_drops() -> ([RippleDrop; 4], usize) {
    RIPPLE_DROPS.lock().map(|g| *g).unwrap_or(([RippleDrop::default(); 4], 0))
}

/// 本帧的岛内控件玻璃列表，由 app::paint_gpu_glass 每帧写入，
/// winit_runner::build_glass_params 读出转成 shader 的 crect/cprm。
/// 用固定数组避免每帧分配；MAX_CTL = shader cbuffer 的槽位数。
static CONTROLS: std::sync::Mutex<([Ctl; MAX_CTL], usize)> =
    std::sync::Mutex::new(([Ctl::none(); MAX_CTL], 0));

/// app 每帧发布控件玻璃几何（egui 逻辑点坐标，相对窗口）。
pub fn set_controls(ctls: &[Ctl]) {
    if let Ok(mut guard) = CONTROLS.lock() {
        let n = ctls.len().min(MAX_CTL);
        guard.0[..n].copy_from_slice(&ctls[..n]);
        guard.1 = n;
    }
}

/// 渲染循环读取本帧控件玻璃列表（egui 逻辑点坐标）。
pub fn controls_snapshot() -> ([Ctl; MAX_CTL], usize) {
    CONTROLS.lock().map(|g| *g).unwrap_or(([Ctl::none(); MAX_CTL], 0))
}

/// Opaque frame descriptor; the real HLSL path builds its own uniform buffer.
#[derive(Clone, Copy)]
pub struct GlassFrame {
    pub body: Rect,
    pub capture: Rect,
}
impl Default for GlassFrame {
    fn default() -> Self { Self { body: Rect::ZERO, capture: Rect::ZERO } }
}

/// Kept for API compatibility; no egui-wgpu callback in the new stack.
pub struct GlassCallback {
    pub frame: GlassFrame,
    pub format: u32, // placeholder for the old wgpu::TextureFormat
}

/// 背景亮度：供 liquid_k 决定深/浅材质（深材质压暗+冷蓝，浅材质通透）。
/// 优先读 wgc::THEME_LUMA——D3D11 渲染循环每 500ms 从玻璃背后的真实桌面帧采样，
/// 与旧 wgpu 栈同机制（theme_luma_commit 过滤过渡帧）；未采样到时用启动时壁纸锚值兜底。
/// 迁移初期这里只读静态壁纸平均值，把 material 钉在半深不浅 → 玻璃偏蓝不透，已修。
pub fn background_luma() -> f32 {
    if let Some(v) = std::env::var("DAOZAI_LIQUID_FORCE_LUMA").ok().and_then(|s| s.parse::<f32>().ok()) {
        return v.clamp(0.0, 1.0);
    }
    // 材质插件启用时，文字/控件明暗按「材质实际渲染出来的岛体」判定，
    // 不再按壁纸采样——深色材质（如黑曜石底）在亮壁纸上也必须用白字。
    if material_theme_active() {
        return f32::from_bits(MATERIAL_THEME_LUMA.load(std::sync::atomic::Ordering::Relaxed));
    }
    // wgc::theme_luma() 启动时被壁纸锚值 seed，之后由 D3D11 采样实时更新。
    crate::wgc::theme_luma()
}

/// 感知亮度（OKLab L*）：深/浅材质按它判断，比 WCAG luma 更贴近「看起来多亮」。
/// 文字对比度仍用 background_luma()/WCAG 校验，两者口径不要混。
pub fn background_tone() -> f32 {
    if let Some(v) = std::env::var("DAOZAI_LIQUID_FORCE_TONE").ok().and_then(|s| s.parse::<f32>().ok()) {
        return v.clamp(0.0, 1.0);
    }
    if material_theme_active() {
        return f32::from_bits(MATERIAL_THEME_TONE.load(std::sync::atomic::Ordering::Relaxed));
    }
    crate::wgc::theme_tone()
}

// 材质输出明暗覆盖：runtime 每 ~200ms 从材质渲染后的岛体区域读回平均 OKLab tone / WCAG luma。
static MATERIAL_THEME_ON: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static MATERIAL_THEME_TONE: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
static MATERIAL_THEME_LUMA: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// 材质渲染出的岛体明暗样本 → 覆盖 background_tone/luma。
pub fn set_material_theme(tone: f32, luma: f32) {
    use std::sync::atomic::Ordering;
    let tone = tone.clamp(0.0, 1.0);
    let luma = luma.clamp(0.0, 1.0);
    let was = MATERIAL_THEME_ON.load(Ordering::Relaxed);
    let prev = f32::from_bits(MATERIAL_THEME_TONE.load(Ordering::Relaxed));
    MATERIAL_THEME_TONE.store(tone.to_bits(), Ordering::Relaxed);
    MATERIAL_THEME_LUMA.store(luma.to_bits(), Ordering::Relaxed);
    MATERIAL_THEME_ON.store(true, Ordering::Relaxed);
    // 只在首次或明暗档位明显变化时记一行，方便实机排查文字/控件配色。
    if !was || (tone - prev).abs() > 0.15 {
        crate::wgc::log(&format!(
            "[material-theme] tone={tone:.3} luma={luma:.3} -> {}",
            if tone > 0.61 { "light-ink" } else { "white-ink" }
        ));
    }
}

/// 材质停用后恢复按壁纸采样判定主题。
pub fn clear_material_theme() {
    MATERIAL_THEME_ON.store(false, std::sync::atomic::Ordering::Relaxed);
}

pub fn material_theme_active() -> bool {
    MATERIAL_THEME_ON.load(std::sync::atomic::Ordering::Relaxed)
}

// 材质是否自绘岛体：0=尚未探测，1=整套外观（材质画岛体），2=仅外圈叠加（如跑马灯）。
// runtime 在材质 shader 换新后用展开态采样岛体中心 alpha 判定；App 据此决定
// 是否让基础皮肤继续画岛体，以及是否保留基础皮肤的按钮/文字样式。
static MATERIAL_BODY_COVERAGE: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);
/// 记录材质是否自绘岛体（runtime 探测结果）。
pub fn set_material_covers_body(covers: bool) {
    MATERIAL_BODY_COVERAGE.store(if covers { 1 } else { 2 }, std::sync::atomic::Ordering::Relaxed);
}
/// 材质停用/切换时清掉探测结果，等待新材质重新探测。
pub fn clear_material_covers_body() {
    MATERIAL_BODY_COVERAGE.store(0, std::sync::atomic::Ordering::Relaxed);
    MATERIAL_COVERS_COLLAPSED.store(false, std::sync::atomic::Ordering::Relaxed);
}
/// `Some(true)` 材质自绘岛体；`Some(false)` 材质只在岛体外圈叠加（保留基础皮肤）；`None` 尚未探测。
pub fn material_covers_body() -> Option<bool> {
    match MATERIAL_BODY_COVERAGE.load(std::sync::atomic::Ordering::Relaxed) {
        1 => Some(true),
        2 => Some(false),
        _ => None,
    }
}
/// 仅外圈叠加材质里「收起态用背景采样盖住岛体」的类型（透明标）：展开态中心透明，
/// 但收起态中心不透明。此类材质必须画在 egui 内容之下，且基础皮肤收起态要让出岛体底色。
static MATERIAL_COVERS_COLLAPSED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub fn set_material_covers_collapsed(on: bool) {
    MATERIAL_COVERS_COLLAPSED.store(on, std::sync::atomic::Ordering::Relaxed);
}
pub fn material_covers_collapsed() -> bool {
    MATERIAL_COVERS_COLLAPSED.load(std::sync::atomic::Ordering::Relaxed)
}
// 叠加型材质 + GPU 玻璃基础皮肤（液态玻璃）时，材质 pass 之前还要画一遍 HLSL 玻璃 pass。
/// 内置玻璃透镜走 HLSL 预编译 PS（而非 WGSL 转译材质）的标志。
/// app 每帧按皮肤设置；runtime 在 draw_glass 里读它选择 lens_ps。
static LENS_HLSL: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// 是否用 HLSL 预编译的玻璃透镜 PS。
pub fn lens_hlsl() -> bool {
    LENS_HLSL.load(std::sync::atomic::Ordering::Relaxed)
}

/// 由 app 每帧同步：皮肤为玻璃透镜且无整体接管材质时置 true。
pub fn set_lens_hlsl(on: bool) {
    LENS_HLSL.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// 长虹玻璃：复用 lens_hlsl 的投影/底座语义，但选 fluted_glass_ps.bin 画棱纹折射。
static FLUTED_HLSL: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// 是否用长虹玻璃 HLSL PS（棱纹法线折射抓屏桌面）。
pub fn fluted_hlsl() -> bool {
    FLUTED_HLSL.load(std::sync::atomic::Ordering::Relaxed)
}

/// 由 app 每帧同步：皮肤为长虹玻璃时置 true。
pub fn set_fluted_hlsl(on: bool) {
    FLUTED_HLSL.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// 当前岛体 HLSL 皮肤对应的预编译 PS 编码：0 = 默认/液态/材质，1 = Lens，2 = Fluted，
/// 3 = Lava，4 = Neon，5 = Frost，6 = Ripple（见 `skin_spec::ShaderKind::hlsl_code`）。
static SKIN_HLSL: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

/// runtime 读取：选择岛体预编译 PS（0 时沿用 lens_ps / glass.ps 的旧选择逻辑）。
pub fn skin_hlsl() -> u8 {
    SKIN_HLSL.load(std::sync::atomic::Ordering::Relaxed)
}

/// 由 app 每帧按 SkinSpec.shader 同步。
pub fn set_skin_hlsl(code: u8) {
    SKIN_HLSL.store(code, std::sync::atomic::Ordering::Relaxed);
}

static MATERIAL_GLASS_UNDER: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// App 每帧同步：材质 pass 之前是否需要先跑内置 HLSL 玻璃 pass。
pub fn set_material_glass_under(on: bool) {
    MATERIAL_GLASS_UNDER.store(on, std::sync::atomic::Ordering::Relaxed);
}
/// runtime 读取：材质 pass 之前先画内置 HLSL 玻璃 pass（或玻璃透镜底座）。
pub fn material_glass_under() -> bool {
    MATERIAL_GLASS_UNDER.load(std::sync::atomic::Ordering::Relaxed)
}

static MATERIAL_VIA_CALLBACK: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// App 每帧同步：外圈叠加 / 收起态覆盖型材质 + 岛体由 egui 自绘的皮肤
/// （经典/奶油/深海/星雨/悬浮云/毛玻璃等）。这类材质的 pass 不在 draw_glass 里画，
/// 而是由 PaintCallback 标记插在「岛体底色之后、内容之前」，运行时在两段 egui
/// 绘制之间执行材质 pass（见 render::material_pass 与 D3d11Runtime::render）。
pub fn set_material_via_callback(on: bool) {
    MATERIAL_VIA_CALLBACK.store(on, std::sync::atomic::Ordering::Relaxed);
}
pub fn material_via_callback() -> bool {
    MATERIAL_VIA_CALLBACK.load(std::sync::atomic::Ordering::Relaxed)
}

/// 材质 `material.shadow`（0..1.5）缺省 1.0：宿主投影强度系数。
/// 同时作用于 egui 多层落影与 HLSL 投影 pass（lightcfg.z 传系数而不是 0/1）。
static MATERIAL_SHADOW_SCALE: std::sync::atomic::AtomicU32 =
    std::sync::atomic::AtomicU32::new(0x3F80_0000); // 1.0f32 bits
pub fn set_material_shadow_scale(v: f32) {
    let v = if v.is_finite() { v.clamp(0.0, 1.5) } else { 1.0 };
    MATERIAL_SHADOW_SCALE.store(v.to_bits(), std::sync::atomic::Ordering::Relaxed);
}
pub fn material_shadow_scale() -> f32 {
    f32::from_bits(MATERIAL_SHADOW_SCALE.load(std::sync::atomic::Ordering::Relaxed))
}

pub fn seed_theme_luma(v: f32) {
    // 播种到 wgc 的实时亮度（app::new 里也直接调 wgc::seed_theme_luma，幂等）。
    crate::wgc::seed_theme_luma(v);
}
pub fn set_morph_scale(v: f32) {
    if let Ok(mut u) = UNIFORMS.lock() { u.morph = v; }
}
pub fn set_liquid_optics(refract_px: f32, chroma_px: f32) {
    if let Ok(mut u) = UNIFORMS.lock() { u.refract = refract_px; u.chroma = chroma_px; }
}
pub fn set_liquid_look(blur: f32, band: f32, edge: f32, op: f32) {
    if let Ok(mut u) = UNIFORMS.lock() { u.blur = blur; u.band = band; u.edge_w = edge; u.edge_op = op; }
}
/// 高光跟随鼠标强度（0~1）→ HLSL `lightcfg.x`。
///
/// app 每帧从 `settings.liquid_light_mode` 同步到这里（0=左上角，1=整个边框）。
pub fn set_light_follow(v: f32) {
    if let Ok(mut u) = UNIFORMS.lock() { u.light_follow = v.clamp(0.0, 1.0); }
}
/// 岛体投影开关 → HLSL lightcfg.z。投影由 shader 在玻璃 pass 里画（egui 侧画会盖住玻璃）。
pub fn set_shadow(enabled: bool) {
    if let Ok(mut u) = UNIFORMS.lock() { u.shadow = if enabled { 1.0 } else { 0.0 }; }
}

pub fn frame_for(
    body: Rect,
    capture: Rect,
    _screen_px: (u32, u32),
    _ppp: f32,
    _radius: f32,
    _morph: f32,
    _tint: [f32; 3],
    _time: f32,
    _pointer: (f32, f32),
    _origin: (f32, f32),
    _lightness: f32,
    _light_follow: f32,
    _controls: &[Ctl],
    _notch: Option<(f32, f32)>,
) -> GlassFrame {
    GlassFrame { body, capture }
}

// ---------------------------------------------------------------------------
// D3D11 HLSL 桥接：app 每帧把岛体几何/材质参数写到这里，渲染循环读取生成 uniform。
// ---------------------------------------------------------------------------

/// 从 egui 点坐标转到 HLSL 需要的物理像素 uniform。
#[derive(Clone, Copy, Default)]
pub struct GlassUniforms {
    /// 岛体 rect（egui 点，相对窗口左上）
    pub body_rect: [f32; 4],
    pub radius: f32,
    pub chroma: f32,
    pub refract: f32,
    pub morph: f32,
    pub material: f32,
    pub blur: f32,
    pub band: f32,
    pub edge_w: f32,
    pub edge_op: f32,
    pub pointer: [f32; 2],
    /// 指针是否真的落在窗口内（cursor_win 为 Some）。WGSL 材质的 Frame 只在
    /// 指针位于岛体矩形内时传坐标，否则传 (-1,-1)。
    pub pointer_active: bool,
    /// 展开进度 0..1（app.progress()），对齐上游 Frame.shape.y。
    pub expansion: f32,
    pub light_follow: f32,
    /// 岛体投影开关（设置「岛体投影」）→ shader lightcfg.z。投影由 HLSL 画在玻璃 pass。
    pub shadow: f32,
    /// 动画时间（app.frame.env.t），供 glass_lens.hlsl 的棚灯相位使用。
    pub time: f32,
    pub active: bool,
}

static UNIFORMS: std::sync::Mutex<GlassUniforms> = std::sync::Mutex::new(GlassUniforms {
    body_rect: [0.0; 4], radius: 0.0, chroma: 0.0, refract: 0.0, morph: 0.0, material: 0.0,
    blur: 0.0, band: 0.0, edge_w: 0.0, edge_op: 0.0, pointer: [0.0; 2],
    pointer_active: false, expansion: 0.0,
    light_follow: 0.0, shadow: 1.0, time: 0.0, active: false,
});

pub fn uniforms() -> GlassUniforms {
    UNIFORMS.lock().map(|u| *u).unwrap_or_default()
}

/// app 的 paint_gpu_glass 每帧写入岛体真实几何/指针/材质。
pub fn set_body(rect: Rect, radius: f32, pointer: (f32, f32), material: f32) {
    if let Ok(mut u) = UNIFORMS.lock() {
        u.body_rect = [rect.left(), rect.top(), rect.width(), rect.height()];
        u.radius = radius;
        u.pointer = [pointer.0, pointer.1];
        u.material = material;
        u.active = true;
    }
}

/// 动画时间 → glass_lens.hlsl 的棚灯相位。
pub fn set_time(v: f32) {
    if let Ok(mut u) = UNIFORMS.lock() { u.time = v; }
}

/// 展开进度（0=药丸，1=完整面板）→ WGSL 材质 Frame.shape.y。
pub fn set_expansion(v: f32) {
    if let Ok(mut u) = UNIFORMS.lock() { u.expansion = v.clamp(0.0, 1.0); }
}

/// 指针是否在窗口内（cursor_win 有值）→ WGSL 材质 Frame.shape.zw 是否有效。
pub fn set_pointer_active(active: bool) {
    if let Ok(mut u) = UNIFORMS.lock() { u.pointer_active = active; }
}

/// 非液态皮肤每帧关掉玻璃 pass。
///
/// `set_body` 只在 `Skin::Liquid` 的绘制路径里调用；如果切到悬浮云/毛玻璃后
/// 不主动清掉 `active`，D3D11 每帧仍会拿最后一次（往往是收起态）的 body_rect
/// 继续画折射，表现为其他皮肤背景里残留一块不会随展开放大的液态玻璃。
pub fn set_active(active: bool) {
    if let Ok(mut u) = UNIFORMS.lock() {
        u.active = active;
    }
}

/// 顶栏/刘海形状参数：`[flare, flare_h, is_notch]`，第三项为 0 时画胶囊圆角矩形。
static SHAPE_PARAMS: std::sync::Mutex<[f32; 3]> = std::sync::Mutex::new([0.0; 3]);
pub fn set_shape(flare: f32, flare_h: f32, is_notch: bool) {
    if let Ok(mut s) = SHAPE_PARAMS.lock() {
        *s = [flare, flare_h, if is_notch { 1.0 } else { 0.0 }];
    }
}
pub fn shape_params() -> [f32; 3] {
    SHAPE_PARAMS.lock().map(|s| *s).unwrap_or([0.0; 3])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn material_theme_overrides_wallpaper_tone() {
        clear_material_theme();
        let base_tone = background_tone();
        let base_luma = background_luma();
        // 深色材质（黑曜石底）在亮壁纸上：主题判定必须改用材质输出的暗值。
        set_material_theme(0.05, 0.01);
        assert!(material_theme_active());
        assert_eq!(background_tone(), 0.05);
        assert_eq!(background_luma(), 0.01);
        clear_material_theme();
        assert_eq!(background_tone(), base_tone);
        assert_eq!(background_luma(), base_luma);
    }

    #[test]
    fn liquid_geometry_can_be_deactivated() {
        set_body(Rect::from_min_size(egui::pos2(10.0, 20.0), egui::vec2(180.0, 48.0)),
                 24.0, (100.0, 44.0), 1.0);
        assert!(uniforms().active);
        assert_eq!(uniforms().body_rect, [10.0, 20.0, 180.0, 48.0]);

        set_active(false);
        assert!(!uniforms().active);
        // 关掉后几何保留但不再被渲染循环使用；再开时由下一帧 set_body 覆盖。
        assert_eq!(uniforms().body_rect, [10.0, 20.0, 180.0, 48.0]);

        set_body(Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(320.0, 260.0)),
                 12.0, (160.0, 130.0), 0.0);
        assert!(uniforms().active);
        assert_eq!(uniforms().body_rect, [0.0, 0.0, 320.0, 260.0]);
        set_active(false);
    }

    #[test]
    fn shape_params_carry_notch_flag() {
        set_shape(17.6, 16.0, true);
        assert_eq!(shape_params(), [17.6, 16.0, 1.0]);
        set_shape(0.0, 8.0, false);
        assert_eq!(shape_params(), [0.0, 8.0, 0.0]);
    }

    #[test]
    fn light_follow_is_wired_and_clamped() {
        // 回归锁：迁移期漏接这条线曾导致「高光跟随鼠标」滑杆完全无效（恒 0）。
        set_light_follow(0.0);
        assert_eq!(uniforms().light_follow, 0.0);
        set_light_follow(0.65);
        assert!((uniforms().light_follow - 0.65).abs() < 1e-6);
        // 越界值要夹到 0..=1，否则 shader 里 saturate 之外的地方可能算出怪方向。
        set_light_follow(3.0);
        assert_eq!(uniforms().light_follow, 1.0);
        set_light_follow(-1.0);
        assert_eq!(uniforms().light_follow, 0.0);
        set_light_follow(1.0);
    }

    #[test]
    fn material_shadow_scale_defaults_to_one_and_clamps() {
        set_material_shadow_scale(1.0);
        assert_eq!(material_shadow_scale(), 1.0);
        set_material_shadow_scale(0.0);
        assert_eq!(material_shadow_scale(), 0.0);
        set_material_shadow_scale(2.5);
        assert_eq!(material_shadow_scale(), 1.5);
        set_material_shadow_scale(-1.0);
        assert_eq!(material_shadow_scale(), 0.0);
        set_material_shadow_scale(f32::NAN);
        assert_eq!(material_shadow_scale(), 1.0);
    }

    #[test]
    fn ripple_drops_keep_newest_four_and_can_be_cleared() {
        clear_ripple_drops();
        assert_eq!(ripple_drops().1, 0);
        for i in 0..6 {
            push_ripple_drop(i as f32, -(i as f32), 10.0 + i as f32, 1.0);
        }
        let (drops, n) = ripple_drops();
        assert_eq!(n, 4, "最多保留 4 滴");
        // 最新在前，最旧两滴被挤掉。
        assert_eq!((drops[0].x, drops[0].t0), (5.0, 15.0));
        assert_eq!((drops[1].x, drops[1].t0), (4.0, 14.0));
        assert_eq!((drops[2].x, drops[2].t0), (3.0, 13.0));
        assert_eq!((drops[3].x, drops[3].t0), (2.0, 12.0));
        clear_ripple_drops();
        let (drops, n) = ripple_drops();
        assert_eq!(n, 0);
        assert!(drops.iter().all(|d| d.amp == 0.0));
    }
}
