//! D3D11 自绘渲染运行时：单 device 上 WGC 抓屏 → HLSL 玻璃 → egui widgets →
//! Present → DComp Commit。从 egui-directx11 的 glass_spike.rs 移植到 windows 0.58。
//!
//! 透明路线：CreateSwapChainForComposition + IDCompositionVisual（逐像素预乘 alpha），
//! 窗口用 WS_EX_NOREDIRECTIONBITMAP，玻璃外区域完全透明显示桌面。

use super::renderer::Renderer;
use super::wgc_capture::WgcCapture;
use std::cell::RefCell;
use std::ptr;
use std::rc::Rc;
use windows::core::Interface;
use windows::Win32::{
    Foundation::{BOOL, HMODULE, HWND, RECT},
    Graphics::{
        Direct3D::{D3D_DRIVER_TYPE_UNKNOWN, D3D_DRIVER_TYPE_WARP, D3D_FEATURE_LEVEL_11_0, D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST},
        Direct3D11::*,
        DirectComposition::{DCompositionCreateDevice2, IDCompositionDevice, IDCompositionTarget, IDCompositionVisual},
        Dxgi::{Common::*, *},
    },
};

pub const MAX_CTL: usize = 32;

/// 按当前皮肤设置主窗口的截图排除：液态需要排除以免 WGC 递归自采样，
/// 非液态保持 WDA_NONE，让普通截图/录屏能录到岛仔。
pub fn set_capture_exclusion(hwnd: HWND, enabled: bool) -> windows::core::Result<()> {
    use windows::Win32::UI::WindowsAndMessaging::{
        SetWindowDisplayAffinity, WDA_EXCLUDEFROMCAPTURE, WDA_NONE,
    };
    unsafe { SetWindowDisplayAffinity(hwnd, if enabled { WDA_EXCLUDEFROMCAPTURE } else { WDA_NONE }) }
}

/// 玻璃层 uniform，布局必须与 shaders/glass.hlsl 的 `cbuffer U` 完全一致（11 x float4）。
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct GlassParams {
    /// [x, y, w, h] 岛体玻璃在窗口内的矩形（物理像素）
    pub bounds: [f32; 4],
    /// [chroma, -, morph, material]
    pub params: [f32; 4],
    /// [radius, texW, texH, -]
    pub extra: [f32; 4],
    /// [r, g, b, a] 玻璃染色
    pub tint: [f32; 4],
    /// [flipY, bg 纹理原点 x, bg 纹理原点 y, -]；bg_tex 已是岛体裁剪图，后两项恒为 0
    pub quad: [f32; 4],
    /// [pointer_x, pointer_y, refract, flat]
    pub misc: [f32; 4],
    /// 控件玻璃矩形（最多 MAX_CTL 个）
    pub crect: [[f32; 4]; MAX_CTL],
    /// 控件玻璃参数 [radius, enabled, magnify, refract]
    pub cprm: [[f32; 4]; MAX_CTL],
    /// 控件材质样式 [style, alpha, -, -]（0普通 1分栏容器暗 2分栏指示器亮）
    pub cstyle: [[f32; 4]; MAX_CTL],
    /// [blur, band, edge_width, edge_opacity]
    pub look: [f32; 4],
    /// [-, -, -, isDComp=1] 逐像素 alpha
    pub notch: [f32; 4],
    /// 光源配置
    pub lightcfg: [f32; 4],
    /// 融球水滴: xy=中心(capture px,顶原点), zw=半宽半高
    pub meta: [f32; 4],
    /// 融球: x=k, y=锚点y, z=开关, w=保留
    pub meta2: [f32; 4],
}


/// WGSL→HLSL 转译材质用的 Frame cbuffer 布局，必须与 prelude.wgsl 的 `struct Frame`
/// 成员顺序逐项对齐（HLSL cbuffer 里每个 vec4 占 16 字节，数组连续排布）。
#[repr(C)]
#[derive(Clone, Copy)]
struct WgslFrame {
    capture: [f32; 4],
    body: [f32; 4],
    shape: [f32; 4],
    notch: [f32; 4],
    env: [f32; 4],
    tint: [f32; 4],
    tex: [f32; 4],
    count: [u32; 4],
    ctl_rect: [[f32; 4]; 16],
    ctl_shape: [[f32; 4]; 16],
    ctl_spring: [[f32; 4]; 16],
    params: [[f32; 4]; 8],
    motion: [f32; 4],
}

impl WgslFrame {
    /// 从内置玻璃参数 + 插件设置构建 WGSL Frame。
    ///
    /// 坐标系必须与上游 `src/d3d12/material/mod.rs` 完全一致：**顶原点、窗口画布物理像素**。
    /// 上游 WGSL 的 `daozai_vs` 把 uv(0,0) 放在顶左，D3D11 内置 glass.vs 放在底左；WGSL 材质
    /// 改用转译出的 `daozai_vs` 后，p = uv * capture.zw 就是顶原点画布坐标，因此这里所有几何
    /// （body / pointer / 控件）都要从 D3D11 底原点翻回顶原点。
    ///
    /// **不要把抓屏残差（quad.yz）加进 body/pointer/控件**：材质像素位置由全屏三角形决定，
    /// p 是渲染目标（窗口画布）坐标而不是背景纹理坐标；窗口被屏幕边缘夹边时 residual 可达
    /// 数百像素，加进 body 会把透镜整体推偏。残差只通过 count.zw（f32 位模式）交给
    /// prelude 的 `sample_backdrop` 做采样偏移。
    fn from_glass(u: &GlassParams, plugin: [f32; 32], bg_w: u32, bg_h: u32,
                  time: f32, capture_origin: (f32, f32), expansion: f32,
                  speed: f32, morph: f32, brightness: f32) -> Self {
        let ppp = u.params[1].max(0.1);
        let canvas_h = u.extra[2];
        // quad.yz：窗口被显示器边缘夹边时 bg 裁剪纹理相对窗口原点的残留偏移（通常 0）。
        // 它只用于背景采样（见 count.zw），不参与画布内的几何定位。
        let rx = u.quad[1];
        let ry = u.quad[2];
        // body：u.bounds 是窗口内底原点物理像素，翻成顶原点画布坐标。
        let body = [
            u.bounds[0],
            canvas_h - u.bounds[1] - u.bounds[3],
            u.bounds[2],
            u.bounds[3],
        ];
        // 指针：上游只在指针位于岛体矩形内时传坐标，否则 (-1,-1)。
        let snap = crate::gpu_glass::uniforms();
        let mut pointer = [-1.0_f32, -1.0_f32];
        if snap.pointer_active {
            let px = u.misc[0];
            let py = canvas_h - u.misc[1];
            if px >= body[0] && px <= body[0] + body[2]
                && py >= body[1] && py <= body[1] + body[3] {
                pointer = [px, py];
            }
        }
        let dock = u.extra[3].round().clamp(0.0, 3.0) as u32;
        let (ctls, count) = crate::gpu_glass::controls_snapshot();
        let mut frame = Self {
            // capture.xy = 抓屏纹理左上角的屏幕物理坐标（供材质判断是否贴屏幕边）；
            // zw = 窗口画布物理尺寸，与 daozai_vs 的 uv 相乘得到画布像素坐标 p。
            capture: [capture_origin.0, capture_origin.1, u.extra[1], u.extra[2]],
            body,
            // shape=[圆角, 展开进度 0..1, 指针.x, 指针.y]（对齐上游 layer.expansion）。
            shape: [u.extra[0], expansion.clamp(0.0, 1.0), pointer[0], pointer[1]],
            notch: [u.notch[0], u.notch[1], u.notch[2], 0.0],
            env: [time, brightness, ppp, 1.0],
            tint: [u.tint[0], u.tint[1], u.tint[2], 1.0],
            tex: [bg_w as f32, bg_h as f32, bg_w as f32, bg_h as f32],
            // count=[控件数, 停靠方向 0顶/1左/2右/3底, residual.x 位模式, residual.y 位模式]。
            // prelude 的 sample_backdrop 用 count.zw 把画布坐标换算成抓屏纹理坐标。
            count: [0, dock, rx.to_bits(), ry.to_bits()],
            ctl_rect: [[0.0; 4]; 16],
            ctl_shape: [[0.0; 4]; 16],
            ctl_spring: [[0.0; 4]; 16],
            params: [[0.0; 4]; 8],
            // motion=[展开速度, 明暗, 形变弹簧, 0]。
            motion: [speed, brightness, morph, 0.0],
        };
        // 控件字段语义对齐上游 controls.rs：
        //   ctl_rect   = [x, y, w, h] 顶原点物理像素（纹理局部）
        //   ctl_shape  = [radius, enabled, hover, press]
        //   ctl_spring = [offset.x, offset.y, scale, role]
        // 协议：超过 16 块时先保留优先角色，再按面积从大到小补足；入选者按面积
        // 从小到大交给着色器（小控件叠在大底板上层）。
        let mut list: Vec<crate::gpu_glass::Ctl> = ctls.iter().take(count).copied().collect();
        if list.len() > 16 {
            let priority = |role: u32| matches!(role, 1 | 3 | 4 | 5 | 6 | 8 | 9 | 10);
            list.sort_by(|a, b| {
                priority(b.role).cmp(&priority(a.role))
                    .then_with(|| b.rect.area().total_cmp(&a.rect.area()))
            });
            list.truncate(16);
        }
        list.sort_by(|a, b| a.rect.area().total_cmp(&b.rect.area()));
        let n = list.len();
        frame.count[0] = n as u32;
        for i in 0..n {
            let c = list[i];
            let r = c.rect;
            frame.ctl_rect[i] = [
                r.min.x * ppp,
                r.min.y * ppp,
                r.width() * ppp,
                r.height() * ppp,
            ];
            frame.ctl_shape[i] = [
                c.radius * ppp,
                if c.alpha > 0.01 { 1.0 } else { 0.0 },
                c.hover.clamp(0.0, 1.0),
                c.press.clamp(0.0, 1.0),
            ];
            frame.ctl_spring[i] = [0.0, 0.0, c.scale.max(0.01), c.role as f32];
        }
        for i in 0..8 {
            let j = i * 4;
            frame.params[i] = [plugin[j], plugin[j + 1], plugin[j + 2], plugin[j + 3]];
        }
        frame
    }
}

/// 湖面水波调试通道（环境变量 `DAOZAI_LAKE_DEBUG`）：0=正常，1=有效坡度灰度，2=白沫 mask。
/// 只在湖面皮肤（skin_hlsl()==6）时写进 meta2.y，避免影响 glass_lens.hlsl 的同槽含义。
fn lake_debug_mode() -> f32 {
    static MODE: std::sync::OnceLock<f32> = std::sync::OnceLock::new();
    *MODE.get_or_init(|| match std::env::var("DAOZAI_LAKE_DEBUG").ok().as_deref() {
        Some("1") | Some("slope") => 1.0,
        Some("2") | Some("mask") => 2.0,
        _ => 0.0,
    })
}

/// app 的 `paint_gpu_glass` 在 `run_ui` 内写当帧的岛体几何/刘海形状/染色快照，
/// 而 `build_glass_params` 在 `run_ui` 之前读，拿到的是上一帧。收起成超宽岛体时
/// body_rect 与肩部 flare 逐帧变化，差一帧就会让玻璃边缘扫过常驻宠物和电量图标，
/// 表现为图标闪烁/抽搐。这里在 run_ui 之后按快照重算，和控件透镜的刷新同理。
fn refresh_glass_uniforms(u: &mut GlassParams) {
    let snap = crate::gpu_glass::uniforms();
    if !snap.active {
        u.bounds = [-10000.0, -10000.0, 1.0, 1.0];
        return;
    }
    // ppp / 画布尺寸 / 停靠方向由 build_glass_params 冻结在 u 里，这里不再从设置反推。
    let ppp = u.params[1].max(0.1);
    let h = u.extra[2];
    let b = snap.body_rect;
    let (bx, by, bw, bh) = (b[0] * ppp, b[1] * ppp, b[2] * ppp, b[3] * ppp);
    u.bounds = [bx, h - by - bh, bw, bh];
    u.extra[0] = snap.radius * ppp;
    u.params = [snap.chroma * ppp, ppp, snap.morph, snap.material];
    // FLAT 诊断：DAOZAI_LIQUID_FLAT=1 原样背景，=2 20px 棋盘网格（看折射/色散）。
    // 文档附录 B 有这个开关，但迁移后 misc.w 被写死 0；这里接回来。
    let flat_mode = std::env::var("DAOZAI_LIQUID_FLAT")
        .ok().and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.0).clamp(0.0, 2.0);
    u.misc = [snap.pointer[0] * ppp, h - snap.pointer[1] * ppp, snap.refract * ppp, flat_mode];
    // 白边宽度固定 0.7 px：look.z 是设备像素，按 ppp 换算。
    // 1 px 在 100% 缩放下实际占 2~2.4 个设备像素（rim 的 AA 覆盖带比线宽本身还宽），
    // 用户反馈偏粗，收窄到 0.7 px；AA 覆盖带同步收窄见 glass.hlsl 的 rim_aa。
    // 不再读 snap.edge_w；设置项保留只为兼容旧 settings.txt，不再影响渲染。
    u.look = [snap.blur * ppp, snap.band * ppp, 0.7 * ppp, snap.edge_op];
    // lightcfg: x=高光模式, y=shadowOnly(材质路径临时置1), z=投影开关, w=展开进度。
    // 投影在 shader 里乘 w：收起态(0)无投影，展开态(1)完整投影（所有皮肤一致）。
    u.lightcfg = [snap.light_follow, 0.0,
        snap.shadow * crate::gpu_glass::material_shadow_scale(), snap.expansion];
    // glass_lens.hlsl 的参数通道（内置液态玻璃不使用 meta2）：
    // x=棚灯动画开关, y=透明反光模式（湖面皮肤时改作调试通道，见 lake_debug_mode）, z=水滴开关, w=时间。
    // 动画开关跟随动效设置；时间用 uniform 里的 env 时间（与 app 的 frame.env.x 同源）。
    let lake_dbg = if crate::gpu_glass::skin_hlsl() == 6 { lake_debug_mode() } else { 0.0 };
    u.meta2 = [if crate::bar_layout::animations_enabled() { 1.0 } else { 0.0 }, lake_dbg, 0.0, snap.time];
    u.tint = if snap.material > 0.5 { [0.96, 0.97, 1.0, 0.10] } else { [0.55, 0.72, 0.90, 0.10] };
    let shape = crate::gpu_glass::shape_params();
    u.notch = [shape[0] * ppp, shape[1] * ppp, shape[2], 1.0];
    // 湖面水波：把点击落水槽位复用进 misc/meta/look/tint（湖面着色器不读这四路的常规含义，
    // 每路 = [局部逻辑点 x, 局部逻辑点 y(y 向上), 落下时刻, 强度]）。仅当湖面皮肤真正出图时覆盖；
    // 叠加材质接管时（material_glass_under）保留原 misc 指针，避免材质 Frame 的指针坐标被污染。
    if crate::gpu_glass::skin_hlsl() == 6 && !crate::gpu_glass::material_glass_under() {
        let (drops, _) = crate::gpu_glass::ripple_drops();
        u.misc = [drops[0].x, drops[0].y, drops[0].t0, drops[0].amp];
        u.meta = [drops[1].x, drops[1].y, drops[1].t0, drops[1].amp];
        u.look = [drops[2].x, drops[2].y, drops[2].t0, drops[2].amp];
        u.tint = [drops[3].x, drops[3].y, drops[3].t0, drops[3].amp];
    }
}

/// 把 app 本帧写入的控件玻璃快照（egui 逻辑点、y 从顶）同步到 shader uniform。
/// 必须在 `ctx.run_ui` 之后调用——app 的 paint_gpu_glass 在 run_ui 内发布控件，
/// 提前读会拿到上一帧，展开/收起动画时残留透镜白边会闪一条竖线。
///
/// 高度基准用 `u.extra[2]`（= build_glass_params 写入、shader 全屏三角形实际使用的
/// 画布物理高）。**不要**用 `window.inner_size().height`：那是窗口的物理像素高，
/// 高 DPI 下与 canvas_h 差一截——控件 y 翻转用错基准会让透镜偏移到面板外。
///
/// ppp 由 `params.y` 显式传入，**不要**再从 canvas_h 反推：过去用 `canvas_h / WIN_H`
/// 在左右停靠时错了——那时画布高是 SIDE_H(600)*ppp 而非 WIN_H(270)*ppp，反推出 2.2 倍
/// 的 ppp，控件透镜全部飞到面板外，表现为「左右停靠时控件没有玻璃效果」。
fn refresh_control_uniforms(u: &mut GlassParams) {
    let canvas_h = u.extra[2];
    let ppp = if u.params[1] > 0.0 { u.params[1] } else { (canvas_h / crate::app::WIN_H).max(0.1) };
    let (ctls, n) = crate::gpu_glass::controls_snapshot();
    let slots = u.cprm.len();
    let n = n.min(slots);
    for (slot, ctl) in ctls.iter().take(n).enumerate() {
        let r = &ctl.rect;
        let rx = r.min.x * ppp;
        let ry = r.min.y * ppp;
        let rw = r.width() * ppp;
        let rh = r.height() * ppp;
        // y 从 egui 顶原点翻到 D3D11 底原点，画布高用 shader 的 extra[2]（=岛体 bounds 同基准）。
        u.crect[slot] = [rx, canvas_h - ry - rh, rw, rh];
        u.cprm[slot] = [ctl.radius * ppp, 1.0, ctl.mag.max(1.0), ctl.refract.max(0.05)];
        u.cstyle[slot] = [ctl.style as f32, ctl.alpha.clamp(0.0, 1.0), 0.0, 0.0];
    }
    // 关键：本帧不用的槽必须清掉启用位，否则沿用上一帧的 cprm.y=1 会画出幽灵透镜
    // （收起后残留的竖白线正是这个）。
    for slot in n..slots {
        u.cprm[slot] = [0.0, 0.0, 1.0, 1.0];
        u.cstyle[slot] = [0.0; 4];
    }
}

/// 主窗口「岛体大小」缩放：把 egui 输出的 IME 位置从放大后的逻辑点换回原生逻辑点。
/// 与 winit_runner::scale_root_input 成对，子窗口不参与。
fn scale_root_platform_output(output: &mut egui::PlatformOutput, scale: f32) {
    if !scale.is_finite() || (scale - 1.0).abs() < 1e-4 {
        return;
    }
    let rect = |r: egui::Rect| {
        egui::Rect::from_min_max(
            egui::pos2(r.min.x * scale, r.min.y * scale),
            egui::pos2(r.max.x * scale, r.max.y * scale),
        )
    };
    if let Some(ime) = output.ime.as_mut() {
        ime.rect = rect(ime.rect);
        ime.cursor_rect = rect(ime.cursor_rect);
    }
}

/// D3D11 暂存纹理是「自下而上 + BGRA」，egui 要「自上而下 + RGBA（预乘）」。
fn bgra_bottom_up_to_rgba_top_down(src: &[u8], row_pitch: usize, w: usize, h: usize) -> Vec<u8> {
    let mut rgba = vec![0u8; w * h * 4];
    for row in 0..h {
        let srow = &src[row * row_pitch..row * row_pitch + w * 4];
        let dst = &mut rgba[(h - 1 - row) * w * 4..];
        for x in 0..w {
            let s = &srow[x * 4..x * 4 + 4];
            let d = &mut dst[x * 4..x * 4 + 4];
            d[0] = s[2];
            d[1] = s[1];
            d[2] = s[0];
            d[3] = s[3];
        }
    }
    rgba
}

/// 从刚画完的 D3D11 渲染目标读回 RGBA 帧（顶原点、预乘 alpha）。
/// 语义对齐 eframe 0.35 `egui_glow::Painter::read_screen_rgba`：
/// egui 的 Screenshot 事件和兼容渲染分层窗口都期待「顶原点 RGBA 预乘」。
/// 只在 egui 显式请求截图时调用，避免每帧 GPU stall。
fn read_back_rt_rgba(
    device: &ID3D11Device,
    ctx: &ID3D11DeviceContext,
    rt: &ID3D11RenderTargetView,
) -> Option<egui::ColorImage> {
    let tex: ID3D11Texture2D = unsafe { rt.GetResource().ok()?.cast().ok()? };
    let mut desc = D3D11_TEXTURE2D_DESC::default();
    unsafe { tex.GetDesc(&mut desc) };
    let (w, h) = (desc.Width as usize, desc.Height as usize);
    if w == 0 || h == 0 { return None; }
    let staging_desc = D3D11_TEXTURE2D_DESC {
        Width: w as u32, Height: h as u32, MipLevels: 1, ArraySize: 1,
        Format: DXGI_FORMAT_R8G8B8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Usage: D3D11_USAGE_STAGING, BindFlags: 0,
        CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
        MiscFlags: 0,
    };
    let mut staging = None;
    if unsafe { device.CreateTexture2D(&staging_desc, None, Some(&mut staging)) }.is_err() { return None; }
    let staging = staging?;
    unsafe { ctx.CopyResource(&staging, &tex); }
    let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
    if unsafe { ctx.Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped)) }.is_err() { return None; }
    // D3D11 纹理行序自下而上、通道 BGRA；egui 要自上而下 RGBA。
    let pitch = mapped.RowPitch as usize;
    let mapped_bytes = unsafe {
        std::slice::from_raw_parts(mapped.pData as *const u8, pitch * h)
    };
    let rgba = bgra_bottom_up_to_rgba_top_down(mapped_bytes, pitch, w, h);
    unsafe { ctx.Unmap(&staging, 0); }
    Some(egui::ColorImage::from_rgba_premultiplied([w, h], &rgba))
}

/// 照搬 eframe 0.35 `glow_integration.rs:715-747` 的 ActionRequested 回灌：
/// `process_viewport_commands` 只把 Screenshot/Cut/Copy/Paste 记进 actions，
/// 真正的像素读回与事件注入必须由集成层完成，否则这些功能全是死数据。
fn drain_actions(
    egui_winit: &mut egui_winit::State,
    actions: &mut Vec<egui_winit::ActionRequested>,
    device: &ID3D11Device,
    ctx: &ID3D11DeviceContext,
    rt: Option<&ID3D11RenderTargetView>,
    _viewport_id: egui::ViewportId,
) {
    if actions.is_empty() { return; }
    for action in actions.drain(..) {
        match action {
            egui_winit::ActionRequested::Screenshot(callback) => {
                // screenshot 必须在 Present 之前读回（FLIP_DISCARD 交换链 Present 后后缓冲内容失效）。
                // egui 0.37 用一次性 ScreenshotCallback 取代了 Event::Screenshot。
                if let Some(image) = rt.and_then(|rt| read_back_rt_rgba(device, ctx, rt)) {
                    callback.complete(std::sync::Arc::new(image));
                }
            }
            egui_winit::ActionRequested::Cut => {
                egui_winit.egui_input_mut().events.push(egui::Event::Cut);
            }
            egui_winit::ActionRequested::Copy => {
                egui_winit.egui_input_mut().events.push(egui::Event::Copy);
            }
            egui_winit::ActionRequested::Paste => {
                if let Some(contents) = crate::clipboard::read_text().or_else(|| egui_winit.clipboard_text()) {
                    let contents = contents.replace("\r\n", "\n");
                    if !contents.is_empty() {
                        egui_winit.egui_input_mut().events.push(egui::Event::Paste(contents));
                    }
                }
            }
            // 自定义事件循环本来就会在 hidden 窗口上继续跑 UI；无需额外动作。
            egui_winit::ActionRequested::PaintWhileHidden => {}
        }
    }
}

struct GlassPipeline {
    vs: ID3D11VertexShader,
    ps: ID3D11PixelShader,
    /// 内置玻璃透镜的 HLSL 预编译 PS（glass_lens_ps.bin）。
    lens_ps: ID3D11PixelShader,
    /// 长虹玻璃的 HLSL 预编译 PS（fluted_glass_ps.bin）：棱纹法线折射抓屏桌面。
    fluted_ps: ID3D11PixelShader,
    /// 独立 HLSL 岛体皮肤 PS：熔岩灯 / 霓虹灯管 / 冰晶霜花 / 湖面水波。
    lava_ps: ID3D11PixelShader,
    neon_ps: ID3D11PixelShader,
    frost_ps: ID3D11PixelShader,
    ripple_ps: ID3D11PixelShader,
    cbuf: ID3D11Buffer,
    sampler: ID3D11SamplerState,
    blend: ID3D11BlendState,
    /// b1：材质插件设置值（8 x float4），内置玻璃不用，仍每帧更新。
    plugin_cbuf: ID3D11Buffer,
    bg_srv: ID3D11ShaderResourceView,
    bg_tex: ID3D11Texture2D,
    bg_w: u32,
    bg_h: u32,
    /// WGSL 材质 Frame cbuffer（b0，1040 字节），HLSL 材质不用。
    wgsl_frame_cbuf: ID3D11Buffer,
}

struct DcompState {
    _device: IDCompositionDevice,
    _visual: IDCompositionVisual,
    _target: IDCompositionTarget,
}

/// 一帧的渲染统计（供 UI 状态行显示）。
#[derive(Clone, Default)]
pub struct FrameStats {
    pub fps: f32,
    pub wgc_live: bool,
    /// 主窗口 run_ui 产出的子 viewport 窗口命令（Visible/OuterPosition/InnerSize 等），
    /// 由 winit_runner 应用到对应子窗口。immediate viewport 的 UI 在主窗口跑，
    /// 命令也在主窗口 output 里，必须传出去否则设置页永远 invisible。
    pub viewport_commands: Vec<(egui::ViewportId, Vec<egui::ViewportCommand>)>,
    /// 本帧仍活跃的 viewport id（app 不再 show_viewport 的窗口要销毁，否则关不掉）。
    pub active_viewports: Vec<egui::ViewportId>,
    /// Present 返回 DXGI_ERROR_DEVICE_REMOVED / DEVICE_RESET：D3D 设备已丢失，
    /// 集成层必须重建 device/swapchain（并重建共享 Renderer 与子窗口），否则黑屏到退出。
    pub device_lost: bool,
}

/// D3D11 抓屏栈诊断：同时输出到 stderr 和 liquid-glass.log。
/// 之前只用 eprintln，日志里看不到重建/失败/watchdog，概率性冻结无从诊断。
fn dlog(msg: &str) {
    eprintln!("[d3d11] {}", msg);
    crate::wgc::log(&format!("d3d11: {}", msg));
}

/// WGC 重建失败后的退避重试状态。抽出来是为了让「退避递增/封顶、失败不 latch、
/// 成功清零」这些自愈规则能脱离 Win32 会话做单测——生产代码与测试共用同一份逻辑。
const WGC_RETRY_BASE_MS: u64 = 500;
const WGC_RETRY_MAX_MS: u64 = 8000;

#[derive(Debug)]
struct WgcRetry {
    at: Option<std::time::Instant>,
    backoff_ms: u64,
}

impl WgcRetry {
    fn new() -> Self {
        Self { at: None, backoff_ms: WGC_RETRY_BASE_MS }
    }

    /// 是否挂着一次待执行的重试。size_mismatch 用它避免每帧重复排期（重建风暴）。
    fn pending(&self) -> bool { self.at.is_some() }

    /// 重试时刻是否已到。
    fn due(&self, now: std::time::Instant) -> bool {
        self.at.is_some_and(|t| now >= t)
    }

    /// 记一次失败：返回本次等待毫秒数并把下次退避翻倍（封顶 WGC_RETRY_MAX_MS）。
    /// 多屏切换中间态常连续失败，退避避免忙等；成功后由 clear() 复位。
    fn schedule(&mut self, now: std::time::Instant) -> u64 {
        let wait = self.backoff_ms.min(WGC_RETRY_MAX_MS);
        self.at = Some(now + std::time::Duration::from_millis(wait));
        self.backoff_ms = (wait.saturating_mul(2)).min(WGC_RETRY_MAX_MS);
        wait
    }

    /// 重建成功后清除待重试时刻并复位退避，下次失败从 200ms 重新起。
    fn clear(&mut self) {
        self.at = None;
        self.backoff_ms = WGC_RETRY_BASE_MS;
    }
}

/// 材质类型探测用的小离屏渲染目标（整画布降采样，不触碰交换链后备缓冲）。
#[cfg(feature="sdk-js")]
struct ProbeTargets {
    tex: ID3D11Texture2D,
    rtv: ID3D11RenderTargetView,
    staging: ID3D11Texture2D,
}

/// 离屏探测渲染目标尺寸：整画布降采样到 128×64 足以区分「整套自绘 / 外圈描边 /
/// 收起态覆盖」，读回仅 32KB，也不会像在交换链上探测那样污染当前帧画面。
#[cfg(feature="sdk-js")]
const PROBE_W: u32 = 128;
#[cfg(feature="sdk-js")]
const PROBE_H: u32 = 64;
/// 统计岛体内部覆盖率时四边内缩的比例（避开轮廓 AA 与外圈描边带）。
#[cfg(feature="sdk-js")]
const PROBE_INSET: f32 = 0.20;
/// 覆盖率（岛体内部不透明像素占比）阈值：达到即认为材质盖住岛体。
#[cfg(feature="sdk-js")]
const PROBE_COVERAGE_THRESHOLD: f32 = 0.50;

/// 在离屏探测结果上统计「岛体内部覆盖率」：
/// - `alphas`：探测 RT 逐像素 alpha（行优先，行 0 为画布顶部，长度 rt_w*rt_h）；
/// - `body`：岛体矩形 [x, y, w, h]（画布顶原点物理像素）；`canvas`：画布物理宽高。
///
/// RT 的每个像素中心按 uv 映射回画布坐标；只有落在 body 内缩 `PROBE_INSET`
/// 区域的像素计入分母，alpha ≥ 64 的计入分子。比只测中心 5 个点更稳：
/// 局部镂空、边缘描边都不会让整块材质被误判。
#[cfg(feature="sdk-js")]
fn probe_coverage(alphas: &[u8], rt_w: u32, rt_h: u32, body: [f32; 4], canvas: (f32, f32)) -> f32 {
    if rt_w == 0 || rt_h == 0 || canvas.0 <= 0.0 || canvas.1 <= 0.0 { return 0.0; }
    let inset = (body[2].min(body[3]) * PROBE_INSET).min(body[2] * 0.45).min(body[3] * 0.45);
    let (bx0, by0) = (body[0] + inset, body[1] + inset);
    let (bx1, by1) = (body[0] + body[2] - inset, body[1] + body[3] - inset);
    if bx1 <= bx0 || by1 <= by0 { return 0.0; }
    let (mut covered, mut total) = (0u32, 0u32);
    for y in 0..rt_h {
        let fy = (y as f32 + 0.5) / rt_h as f32 * canvas.1;
        if fy < by0 || fy >= by1 { continue; }
        for x in 0..rt_w {
            let fx = (x as f32 + 0.5) / rt_w as f32 * canvas.0;
            if fx < bx0 || fx >= bx1 { continue; }
            total += 1;
            let idx = (y * rt_w + x) as usize;
            if alphas.get(idx).copied().unwrap_or(0) >= 64 { covered += 1; }
        }
    }
    if total == 0 { 0.0 } else { covered as f32 / total as f32 }
}

/// 覆盖率 → (是否整套自绘岛体 covers-body, 是否收起态覆盖岛体 overlay-covers-collapsed)。
/// 展开态盖住 → covers-body；展开态透明但收起态盖住 → overlay-covers-collapsed（透明标）；
/// 两态都透明 → overlay-only（描边型，保留基础皮肤）。
#[cfg(feature="sdk-js")]
fn classify_material_coverage(expanded: f32, collapsed: f32) -> (bool, bool) {
    let covers = expanded >= PROBE_COVERAGE_THRESHOLD;
    let covers_collapsed = !covers && collapsed >= PROBE_COVERAGE_THRESHOLD;
    (covers, covers_collapsed)
}

/// 渲染运行时。持有窗口生命周期内不能重建的 D3D/DComp 状态。
pub struct D3d11Runtime {
    device: ID3D11Device,
    ctx: ID3D11DeviceContext,
    swap: IDXGISwapChain1,
    rt: Option<ID3D11RenderTargetView>,
    dcomp: DcompState,
    glass: GlassPipeline,
    /// 当前激活材质包编译出的像素着色器；None 时用内置玻璃 PS。
    #[cfg(feature="sdk-js")]
    material_ps: Option<ID3D11PixelShader>,
    /// WGSL 转译材质配套的顶点着色器（daozai_vs，与 WGSL 同坐标系）；None 时用内置玻璃 VS。
    #[cfg(feature="sdk-js")]
    material_vs: Option<ID3D11VertexShader>,
    #[cfg(feature="sdk-js")]
    material_gen: u64,
    /// 已探测过「是否自绘岛体」的材质 generation；不等时在下一帧做一次中心 alpha 采样。
    #[cfg(feature="sdk-js")]
    material_probe_gen: u64,
    /// 已探测过的材质参数版本：参数改变可能改变覆盖语义（如是否覆盖岛体），需要重探。
    #[cfg(feature="sdk-js")]
    material_probe_epoch: u64,
    /// 离屏探测资源（彩色 RT + 可读回暂存纹理），懒创建。
    #[cfg(feature="sdk-js")]
    probe_targets: Option<ProbeTargets>,
    /// 已记录过 PaintCallback 切分日志的材质 generation（诊断用）。
    #[cfg(feature="sdk-js")]
    material_split_gen: u64,
    /// 当前材质是否 WGSL 转译而来（Frame cbuffer 布局 vs GlassParams 布局）。
    #[cfg(feature="sdk-js")]
    material_is_wgsl: bool,
    /// 叠加型材质 + 玻璃透镜皮肤时的「底座透镜材质」（内置 glass_lens.wgsl）。
    #[cfg(feature="sdk-js")]
    base_ps: Option<ID3D11PixelShader>,
    #[cfg(feature="sdk-js")]
    base_vs: Option<ID3D11VertexShader>,
    #[cfg(feature="sdk-js")]
    base_gen: u64,
    #[cfg(feature="sdk-js")]
    base_is_wgsl: bool,
    /// 材质输出明暗采样：节流时刻与读回暂存纹理（用于决定文字/控件主题色）。
    #[cfg(feature="sdk-js")]
    material_theme_last: Option<std::time::Instant>,
    #[cfg(feature="sdk-js")]
    material_theme_staging: Option<ID3D11Texture2D>,
    /// 诊断：WGSL Frame 几何日志节流（前 12 秒每秒一次）。
    diag_last_t: f32,
    diag_frame_count: u32,
    /// WGSL 材质帧：动画时间、抓屏纹理左上角的屏幕坐标、展开动效状态。
    wgsl_time: f32,
    wgsl_origin: (f32, f32),
    wgsl_last_time: f32,
    wgsl_prev_expansion: Option<f32>,
    wgsl_morph: f32,
    wgc: Option<WgcCapture>,
    /// 当前 WGC 会话所抓显示器在虚拟桌面中的原点；窗口换屏后与当前屏不同则重建。
    wgc_monitor_origin: Option<(i32, i32)>,
    wgc_ever_frame: bool,
    /// 创建当前 WGC 会话时的桌面拓扑代数。与 `wgc::topo_epoch()` 不等说明
    /// 换过分辨率/显示模式：会话绑定的主屏/帧尺寸已失效，必须重建（社区标准做法：
    /// item size 变化时对 frame pool 做 Recreate；这里整个会话重建，等价且更简单）。
    wgc_epoch: u64,
    /// 重建失败后的退避重试。多屏切换中间态 WgcCapture::new 常失败，
    /// 不能一次失败就永久放弃（否则玻璃定格不自愈）；按 0.2/0.4/0.8...s 退避重试。
    wgc_retry: WgcRetry,
    /// 最近一次成功抓到帧的时刻。会话可能在稳定期中间建立、之后因 DWM 重组
    /// 永久不送帧；此时拿不到帧 → 尺寸校验也无从触发 → 必须靠 watchdog 重建。
    /// 社区 streaming 项目「重建后 confirm 新帧到达」同款。
    wgc_last_frame_at: Option<std::time::Instant>,
    pub egui_ctx: egui::Context,
    /// 所有 viewport 共用同一个 Renderer/TexturePool：egui 字体图集是 Context 级单例，
    /// 各窗口各自 Renderer 会导致 partial 纹理更新 pos 套到旧图集上越界（文字错乱+闪退）。
    egui_renderer: Rc<RefCell<Renderer>>,
    egui_winit: Option<egui_winit::State>,
    frames: u64,
    last_report: std::time::Instant,
    fps: f32,
    /// 上一帧 egui 请求的重绘延迟（about_to_wait 用）
    pub repaint_delay: std::time::Duration,
    /// 主窗口 viewport 信息（窗口命令处理用）
    viewport_info: egui::ViewportInfo,
    actions: Vec<egui_winit::ActionRequested>,
}

impl D3d11Runtime {
    /// 子 viewport 必须复用主窗口的 device/context/Renderer：egui 字体图集是
    /// Context 级单例，各窗口独立 Renderer 会让 partial 纹理更新越界闪退。
    pub fn device(&self) -> ID3D11Device { self.device.clone() }
    pub fn device_context(&self) -> ID3D11DeviceContext { self.ctx.clone() }
    pub fn shared_renderer(&self) -> Rc<RefCell<Renderer>> { self.egui_renderer.clone() }
    /// 第一次启动：新建 egui Context。恢复路径请用 `new_with_ctx` 保留原 Context，
    /// 否则 Shell / 后台线程手里的旧 Context 会和新渲染栈脱节（repaint 与字体图集全断）。
    pub fn new(window: &winit::window::Window, prefer_dgpu: bool) -> windows::core::Result<Self> {
        Self::new_with_ctx(window, egui::Context::default(), prefer_dgpu)
    }

    /// 用既有 egui Context 重建 D3D11 栈（suspended/resume、设备丢失恢复共用）。
    pub fn new_with_ctx(window: &winit::window::Window, egui_ctx: egui::Context, prefer_dgpu: bool) -> windows::core::Result<Self> {
        use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
        let RawWindowHandle::Win32(h) = window.window_handle().unwrap().as_raw() else {
            return Err(windows::core::Error::from_hresult(windows::Win32::Foundation::E_FAIL));
        };
        let size = window.inner_size();
        // 截图排除由 winit_runner 按「当前是否液态皮肤」逐帧管理，不在这里无条件设置。
        // 旧逻辑所有皮肤都排除，导致非液态岛仔也无法被截图/录制；液态需要排除是为
        // 避免 WGC 递归自采样，非液态不抓屏，应保持 WDA_NONE。
        eprintln!("[d3d11] create_device_swap {}x{} hwnd={:?}", size.width, size.height, h.hwnd.get());
        let (device, ctx, swap, dcomp) = match Self::create_device_swap(HWND(h.hwnd.get() as _), size.width, size.height, prefer_dgpu) {
            Ok(v) => { eprintln!("[d3d11] device/swap/dcomp OK"); v }
            Err(e) => { eprintln!("[d3d11] device/swap FAILED: {:?}", e); return Err(e); }
        };
        let rt = Self::create_rt(&device, &swap)?;

        let egui_renderer = Rc::new(RefCell::new(Renderer::new(&device)?));
        let egui_winit = egui_winit::State::new(
            egui_ctx.clone(), egui_ctx.viewport_id(), window, None, None, None);

        // WGC 与主 device 同一份，CopyResource 纯 GPU、零回读。
        // 按需启动：初始不创建抓屏会话，等 render() 第一次发现需要玻璃/材质 pass
        // （液态玻璃 / 玻璃透镜 / 插件材质）时才建；普通皮肤或关闭材质时释放整屏帧池。
        // bg_tex 只保存岛体大小的裁剪区域，不再保存整屏帧：WGC 帧池仍是整屏，
        // 但常驻的 sampled texture 只有画布大小（2560x1440 时省约 14.7MB）。
        let bg_w = size.width.max(1);
        let bg_h = size.height.max(1);
        eprintln!("[d3d11] creating glass pipeline bg(crop)={}x{}", bg_w, bg_h);
        let glass = match Self::create_glass_pipeline(&device, bg_w, bg_h) {
            Ok(g) => { eprintln!("[d3d11] glass pipeline OK"); g }
            Err(e) => { eprintln!("[d3d11] glass pipeline FAILED: {:?}", e); return Err(e); }
        };

        Ok(Self {
            device, ctx, swap, rt: Some(rt), dcomp, glass, wgc: None, wgc_monitor_origin: None,
            #[cfg(feature="sdk-js")]
            material_ps: None,
            #[cfg(feature="sdk-js")]
            material_vs: None,
            #[cfg(feature="sdk-js")]
            material_gen: 0,
            #[cfg(feature="sdk-js")]
            material_probe_gen: 0,
            #[cfg(feature="sdk-js")]
            material_probe_epoch: 0,
            #[cfg(feature="sdk-js")]
            probe_targets: None,
            #[cfg(feature="sdk-js")]
            material_split_gen: 0,
            #[cfg(feature="sdk-js")]
            material_is_wgsl: false,
            #[cfg(feature="sdk-js")]
            base_ps: None,
            #[cfg(feature="sdk-js")]
            base_vs: None,
            #[cfg(feature="sdk-js")]
            base_gen: 0,
            #[cfg(feature="sdk-js")]
            base_is_wgsl: false,
            #[cfg(feature="sdk-js")]
            material_theme_last: None,
            #[cfg(feature="sdk-js")]
            material_theme_staging: None,
            diag_last_t: -1.0,
            diag_frame_count: 0,
            wgsl_time: 0.0,
            wgsl_origin: (0.0, 0.0),
            wgsl_last_time: -1.0,
            wgsl_prev_expansion: None,
            wgsl_morph: 0.0,
            wgc_ever_frame: false, wgc_epoch: 0,
            wgc_retry: WgcRetry::new(), wgc_last_frame_at: None,
            egui_ctx, egui_renderer, egui_winit: Some(egui_winit),
            frames: 0, last_report: std::time::Instant::now(), fps: 0.0,
            repaint_delay: std::time::Duration::ZERO,
            viewport_info: egui::ViewportInfo::default(), actions: Vec::new(),
        })
    }

    /// 根据启动期快照选择 D3D11 适配器。
    ///
    /// 关闭独显偏好时保持原来的行为：直接用 DXGI 的默认（第 0 个）适配器。
    /// 开启时枚举适配器，跳过软件适配器和 Microsoft Basic Render Driver，
    /// 优先独立显存更大的卡；没有独显则退回默认适配器。
    fn choose_adapter(factory: &IDXGIFactory2, prefer_dgpu: bool) -> windows::core::Result<IDXGIAdapter> {
        if !prefer_dgpu {
            return unsafe { factory.EnumAdapters(0) };
        }

        let factory1: IDXGIFactory1 = factory.cast()?;
        let mut best_discrete: Option<(u64, String, IDXGIAdapter1)> = None;
        for index in 0..16u32 {
            let adapter = match unsafe { factory1.EnumAdapters1(index) } {
                Ok(adapter) => adapter,
                Err(error) if error.code() == DXGI_ERROR_NOT_FOUND => break,
                Err(error) => return Err(error),
            };
            let desc = unsafe { adapter.GetDesc1()? };
            if desc.Flags & (DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32) != 0 || desc.VendorId == 0x1414 {
                continue;
            }
            let score = Self::adapter_score(&desc);
            let name = String::from_utf16_lossy(
                &desc.Description[..desc.Description.iter().position(|&c| c == 0).unwrap_or(128)],
            );
            if score & (1u64 << 62) != 0
                && best_discrete.as_ref().map_or(true, |(s, _, _)| score > *s)
            {
                best_discrete = Some((score, name, adapter));
            }
        }

        if let Some((score, name, adapter)) = best_discrete {
            eprintln!("[d3d11] adapter selected: {name} (score {score})");
            return adapter.cast();
        }
        eprintln!("[d3d11] no discrete adapter found, falling back to default");
        unsafe { factory.EnumAdapters(0) }
    }

    fn adapter_score(desc: &DXGI_ADAPTER_DESC1) -> u64 {
        // NVIDIA / AMD 基本都是独显；Intel 只有在独立显存达到 1 GiB 时才按独显排序
        // （新版 Arc 独显满足，核显通常不满足）。
        let discrete = matches!(desc.VendorId, 0x10DE | 0x1002)
            || (desc.VendorId == 0x8086 && desc.DedicatedVideoMemory >= 1024 * 1024 * 1024);
        let mut score = (desc.DedicatedVideoMemory.min(u64::MAX as usize) as u64).min(u64::MAX - 1);
        if discrete {
            score = score.saturating_add(1u64 << 62);
        }
        score
    }

    /// 硬件 D3D11 设备创建/交换链/DComp 任一步失败时，退回 WARP 软件渲染。
    /// 这样某些显卡驱动崩溃或黑屏时岛仔仍能显示（性能较低，但功能可用）。
    fn create_device_swap(window: HWND, w: u32, h: u32, prefer_dgpu: bool)
        -> windows::core::Result<(ID3D11Device, ID3D11DeviceContext, IDXGISwapChain1, DcompState)> {
        let factory: IDXGIFactory2 = unsafe { CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS::default()) }?;
        let hardware = (|| -> windows::core::Result<_> {
            let adapter = Self::choose_adapter(&factory, prefer_dgpu)?;
            Self::create_device_swap_with(&factory, window, w, h, Some(&adapter), D3D_DRIVER_TYPE_UNKNOWN)
        })();
        match hardware {
            Ok(parts) => Ok(parts),
            Err(error) => {
                dlog(&format!("hardware D3D11 init failed ({error:?}), falling back to WARP software rendering"));
                Self::create_device_swap_with(&factory, window, w, h, None, D3D_DRIVER_TYPE_WARP)
            }
        }
    }

    fn create_device_swap_with(
        factory: &IDXGIFactory2, window: HWND, w: u32, h: u32,
        adapter: Option<&IDXGIAdapter>, driver: windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE,
    ) -> windows::core::Result<(ID3D11Device, ID3D11DeviceContext, IDXGISwapChain1, DcompState)> {
        let mut device = None;
        let mut ctx = None;
        unsafe {
            // windows 0.58: 第 3 参 software 是 Param<HMODULE>，与 0.62 直接 HMODULE 不同。
            D3D11CreateDevice(
                adapter, driver, HMODULE(ptr::null_mut()),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT, Some(&[D3D_FEATURE_LEVEL_11_0]),
                D3D11_SDK_VERSION, Some(&mut device), None, Some(&mut ctx),
            )?;
        }
        let device = device.unwrap();
        let ctx = ctx.unwrap();

        let desc = DXGI_SWAP_CHAIN_DESC1 {
            Width: w, Height: h,
            Format: DXGI_FORMAT_R8G8B8A8_UNORM,
            Stereo: BOOL(0),
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
            BufferCount: 2,
            Scaling: DXGI_SCALING_STRETCH,
            SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
            AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
            Flags: 0,
        };
        let swap = unsafe { factory.CreateSwapChainForComposition(&device, &desc, None)? };

        let dxgi_device: IDXGIDevice = device.cast()?;
        let dcomp: IDCompositionDevice = unsafe { DCompositionCreateDevice2(&dxgi_device)? };
        let visual: IDCompositionVisual = unsafe { dcomp.CreateVisual()? };
        let target: IDCompositionTarget = unsafe { dcomp.CreateTargetForHwnd(window, true)? };
        unsafe {
            visual.SetContent(&swap)?;
            target.SetRoot(&visual)?;
            dcomp.Commit()?;
        }
        let dcomp_state = DcompState { _device: dcomp, _visual: visual, _target: target };
        Ok((device, ctx, swap, dcomp_state))
    }

    fn create_rt(device: &ID3D11Device, swap: &IDXGISwapChain1) -> windows::core::Result<ID3D11RenderTargetView> {
        let tex = unsafe { swap.GetBuffer::<ID3D11Texture2D>(0)? };
        let mut rt = None;
        unsafe { device.CreateRenderTargetView(&tex, None, Some(&mut rt))? };
        Ok(rt.unwrap())
    }

    fn create_glass_pipeline(device: &ID3D11Device, bg_w: u32, bg_h: u32) -> windows::core::Result<GlassPipeline> {
        let vs_blob = include_bytes!("../../shaders/glass_vs.bin");
        let ps_blob = include_bytes!("../../shaders/glass_ps.bin");
        let lens_ps_blob = include_bytes!("../../shaders/glass_lens_ps.bin");
        let fluted_ps_blob = include_bytes!("../../shaders/fluted_glass_ps.bin");
        let lava_ps_blob = include_bytes!("../../shaders/lava_lamp_ps.bin");
        let neon_ps_blob = include_bytes!("../../shaders/neon_tube_ps.bin");
        let frost_ps_blob = include_bytes!("../../shaders/ice_frost_ps.bin");
        let ripple_ps_blob = include_bytes!("../../shaders/lake_ripple_ps.bin");
        unsafe {
            let mut vs = None;
            device.CreateVertexShader(vs_blob, None, Some(&mut vs))?;
            let mut ps = None;
            device.CreatePixelShader(ps_blob, None, Some(&mut ps))?;
            let mut lens_ps = None;
            device.CreatePixelShader(lens_ps_blob, None, Some(&mut lens_ps))?;
            let mut fluted_ps = None;
            device.CreatePixelShader(fluted_ps_blob, None, Some(&mut fluted_ps))?;
            let mut lava_ps = None;
            device.CreatePixelShader(lava_ps_blob, None, Some(&mut lava_ps))?;
            let mut neon_ps = None;
            device.CreatePixelShader(neon_ps_blob, None, Some(&mut neon_ps))?;
            let mut frost_ps = None;
            device.CreatePixelShader(frost_ps_blob, None, Some(&mut frost_ps))?;
            let mut ripple_ps = None;
            device.CreatePixelShader(ripple_ps_blob, None, Some(&mut ripple_ps))?;
            let mut cbuf = None;
            device.CreateBuffer(
                &D3D11_BUFFER_DESC {
                    ByteWidth: std::mem::size_of::<GlassParams>() as u32,
                    Usage: D3D11_USAGE_DYNAMIC,
                    BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32,
                    CPUAccessFlags: D3D11_CPU_ACCESS_WRITE.0 as u32,
                    MiscFlags: 0, StructureByteStride: 0,
                }, None, Some(&mut cbuf))?;
            // b1: 32 个材质插件参数（8 x float4）。内置玻璃不读它，但材质 pass 需要。
            let mut plugin_cbuf = None;
            device.CreateBuffer(
                &D3D11_BUFFER_DESC {
                    ByteWidth: 32 * std::mem::size_of::<f32>() as u32,
                    Usage: D3D11_USAGE_DYNAMIC,
                    BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32,
                    CPUAccessFlags: D3D11_CPU_ACCESS_WRITE.0 as u32,
                    MiscFlags: 0, StructureByteStride: 0,
                }, None, Some(&mut plugin_cbuf))?;
            let mut sampler = None;
            device.CreateSamplerState(
                &D3D11_SAMPLER_DESC {
                    Filter: D3D11_FILTER_MIN_MAG_MIP_LINEAR,
                    AddressU: D3D11_TEXTURE_ADDRESS_CLAMP,
                    AddressV: D3D11_TEXTURE_ADDRESS_CLAMP,
                    AddressW: D3D11_TEXTURE_ADDRESS_CLAMP,
                    ComparisonFunc: D3D11_COMPARISON_ALWAYS,
                    BorderColor: [0.0; 4], MaxAnisotropy: 1,
                    MinLOD: 0.0, MaxLOD: f32::MAX, MipLODBias: 0.0,
                }, Some(&mut sampler))?;
            let mut blend = None;
            device.CreateBlendState(
                &D3D11_BLEND_DESC {
                    AlphaToCoverageEnable: BOOL(0), IndependentBlendEnable: BOOL(0),
                    RenderTarget: [D3D11_RENDER_TARGET_BLEND_DESC {
                        BlendEnable: BOOL(1),
                        SrcBlend: D3D11_BLEND_ONE, DestBlend: D3D11_BLEND_INV_SRC_ALPHA,
                        BlendOp: D3D11_BLEND_OP_ADD,
                        SrcBlendAlpha: D3D11_BLEND_ONE, DestBlendAlpha: D3D11_BLEND_INV_SRC_ALPHA,
                        BlendOpAlpha: D3D11_BLEND_OP_ADD,
                        RenderTargetWriteMask: D3D11_COLOR_WRITE_ENABLE_ALL.0 as u8,
                    }; 8],
                }, Some(&mut blend))?;

            // 背景纹理：BGRA，尺寸匹配 WGC 帧。初始全黑（WGC 首帧后由 CopyResource 覆盖）。
            // MipLevels=0 + RENDER_TARGET + GENERATE_MIPS：大半径磨砂走 mip 链做区域平均，
            // 比稀疏多点采样更接近高斯，不会在高对比线条上留下重影。
            let desc = D3D11_TEXTURE2D_DESC {
                Width: bg_w, Height: bg_h, MipLevels: 0, ArraySize: 1,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Usage: D3D11_USAGE_DEFAULT,
                BindFlags: (D3D11_BIND_SHADER_RESOURCE.0 | D3D11_BIND_RENDER_TARGET.0) as u32,
                CPUAccessFlags: 0, MiscFlags: D3D11_RESOURCE_MISC_GENERATE_MIPS.0 as u32,
            };
            let mut bg_tex = None;
            device.CreateTexture2D(&desc, None, Some(&mut bg_tex))?;
            let bg_tex = bg_tex.unwrap();
            let mut bg_srv = None;
            device.CreateShaderResourceView(&bg_tex, None, Some(&mut bg_srv))?;
            // WGSL 材质 Frame cbuffer（65 x float4 = 1040 字节），HLSL 材质不用但仍创建。
            let mut wgsl_frame_cbuf = None;
            device.CreateBuffer(
                &D3D11_BUFFER_DESC {
                    ByteWidth: std::mem::size_of::<WgslFrame>() as u32,
                    Usage: D3D11_USAGE_DYNAMIC,
                    BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32,
                    CPUAccessFlags: D3D11_CPU_ACCESS_WRITE.0 as u32,
                    MiscFlags: 0, StructureByteStride: 0,
                }, None, Some(&mut wgsl_frame_cbuf))?;

            Ok(GlassPipeline {
                vs: vs.unwrap(), ps: ps.unwrap(), lens_ps: lens_ps.unwrap(), fluted_ps: fluted_ps.unwrap(),
                lava_ps: lava_ps.unwrap(), neon_ps: neon_ps.unwrap(), frost_ps: frost_ps.unwrap(), ripple_ps: ripple_ps.unwrap(),
                cbuf: cbuf.unwrap(),
                plugin_cbuf: plugin_cbuf.unwrap(),
                sampler: sampler.unwrap(), blend: blend.unwrap(),
                bg_srv: bg_srv.unwrap(), bg_tex, bg_w, bg_h,
                wgsl_frame_cbuf: wgsl_frame_cbuf.unwrap(),
            })
        }
    }

    /// 画布尺寸变化时重建岛体大小的裁剪纹理。WGC 帧池仍是整屏，但 shader 采样
    /// 的目标只需要画布这一块，没必要常驻一张 2560x1440 的背景纹理。
    fn ensure_bg_texture(&mut self, w: u32, h: u32) -> bool {
        if w == 0 || h == 0 || (self.glass.bg_w == w && self.glass.bg_h == h) {
            return true;
        }
        // 同样要带完整 mip 链：磨砂模糊的 SampleLevel 会取 >0 的 LOD。
        let desc = D3D11_TEXTURE2D_DESC {
            Width: w, Height: h, MipLevels: 0, ArraySize: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: (D3D11_BIND_SHADER_RESOURCE.0 | D3D11_BIND_RENDER_TARGET.0) as u32,
            CPUAccessFlags: 0, MiscFlags: D3D11_RESOURCE_MISC_GENERATE_MIPS.0 as u32,
        };
        let built = unsafe {
            let mut tex = None;
            if self.device.CreateTexture2D(&desc, None, Some(&mut tex)).is_err() { return false; }
            let tex = tex.unwrap();
            let mut srv = None;
            if self.device.CreateShaderResourceView(&tex, None, Some(&mut srv)).is_err() { return false; }
            (tex, srv.unwrap())
        };
        self.glass.bg_tex = built.0;
        self.glass.bg_srv = built.1;
        self.glass.bg_w = w;
        self.glass.bg_h = h;
        dlog(&format!("glass bg crop texture {}x{}", w, h));
        true
    }

    /// 释放 WGC 会话与整屏帧池：当前皮肤/材质不需要玻璃 pass 时调用。
    /// bg_tex 是画布大小的小纹理，保留复用；下次需要抓屏时重新建会话即可。
    fn release_wgc(&mut self) {
        if self.wgc.take().is_some() {
            dlog("WGC released (glass/material pass inactive)");
            self.wgc_monitor_origin = None;
            self.wgc_ever_frame = false;
            self.wgc_epoch = 0;
            self.wgc_retry.clear();
            self.wgc_last_frame_at = None;
        }
    }

    /// 换分辨率/显示模式后重建 WGC 抓屏会话。
    ///
    /// 微软官方（screen-capture）与主线 `recreate_after_device_lost()` 的标准做法：
    /// item 尺寸变化时对 frame pool 做 Recreate、丢弃旧帧。这里直接 drop 旧会话再
    /// `WgcCapture::new`：new 内部重新取窗口所在屏 HMONITOR + item.Size() 建 pool/session，
    /// 覆盖「换分辨率」和「主屏互换/扩展复制」两种情形，且旧帧一并丢弃。
    /// bg_tex 现在只跟画布大小走（见 ensure_bg_texture），不再跟着整屏帧重建。
    fn rebuild_wgc(&mut self, hwnd: HWND) {
        let epoch = crate::wgc::topo_epoch();
        // 关键：new 失败（多屏切换中间态主屏 item 暂不可用）时**不设 None、不更新 epoch**，
        // 保留旧会话 + 退避重试。否则 epoch 被标记为已处理 → 永不重建 → 玻璃永久定格。
        // 这正是社区 streaming 项目反复强调的「reinit 失败不能 latch 成永久状态」。
        let fresh = match WgcCapture::new(&self.device, hwnd) {
            Ok(c) => c,
            Err(e) => {
                let wait = self.wgc_retry.schedule(std::time::Instant::now());
                dlog(&format!("topology epoch={} rebuild WGC failed ({:?}), retry in {}ms",
                              epoch, e, wait));
                return;
            }
        };
        let (bw, bh) = fresh.size();
        dlog(&format!("topology epoch={} rebuild WGC pool {}x{} (bg crop stays {}x{})",
                      epoch, bw, bh, self.glass.bg_w, self.glass.bg_h));
        // 全部成功：换上新会话、标记 epoch 已处理、清退避（下次拓扑变化从 200ms 重新起）。
        self.wgc_monitor_origin = Some(fresh.capture_origin());
        self.wgc = Some(fresh);
        self.wgc_ever_frame = false;
        self.wgc_epoch = epoch;
        self.wgc_retry.clear();
        // watchdog 从重建时刻起算：若 1.5s 内没有新帧到达，说明这个会话是「活的但不送帧」，
        // 需要再重建（稳定期中间建立的会话常这样）。
        self.wgc_last_frame_at = Some(std::time::Instant::now());
    }

    /// 窗口尺寸变化：重建 RT（swap 由 DComp 持有，ResizeBuffers 即可）。
    pub fn resize(&mut self, w: u32, h: u32) {
        if w == 0 || h == 0 { return; }
        self.rt.take();
        unsafe { let _ = self.swap.ResizeBuffers(2, w, h, DXGI_FORMAT_R8G8B8A8_UNORM, DXGI_SWAP_CHAIN_FLAG(0)); }
        self.rt = Self::create_rt(&self.device, &self.swap).ok();
    }

    /// 取 egui-winit 输入（由事件循环在 Redraw 时调用）。
    pub fn take_input(&mut self, window: &winit::window::Window) -> egui::RawInput {
        self.egui_winit.as_mut().unwrap().take_egui_input(window)
    }

    pub fn on_window_event(&mut self, window: &winit::window::Window, event: &winit::event::WindowEvent) -> bool {
        let resp = self.egui_winit.as_mut().unwrap().on_window_event(window, event);
        if !resp.consumed {
            if let winit::event::WindowEvent::Resized(s) = event {
                self.resize(s.width, s.height);
            }
        }
        resp.repaint
    }

    /// 渲染一帧：clear 透明 → 抓屏 → HLSL 玻璃 → egui → Present → Commit。
    /// `run_ui` 回调里调用岛仔的 Shell 绘制逻辑。`root_scale` 只作用于主窗口的
    /// 输入/输出换算（设置里的「岛体大小」），不碰全局 zoom。
    pub fn render(&mut self, window: &winit::window::Window, origin: (f32, f32),
                  params: &GlassParams, input: egui::RawInput, root_scale: f32,
                  mut run_ui: impl FnMut(&egui::Context, &mut egui::Ui),
                  before_paint: impl FnOnce()) -> FrameStats {
        // 重建触发条件（社区「持续自愈状态机」）：
        //   ① 拓扑 epoch 变化；② 上次重建失败后的退避到期；③ 帧尺寸与 bg 纹理不匹配。
        // 三者任一即重建，且失败会继续退避重试，不再一次失败就永久 latch。
        use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
        let hwnd = match window.window_handle().map(|h| h.as_raw()) {
            Ok(RawWindowHandle::Win32(h)) => HWND(h.hwnd.get() as _),
            _ => HWND(std::ptr::null_mut()),
        };
        // 仅当本帧确实要画玻璃/材质 pass 时才需要 WGC 抓屏（build_glass_params 按
        // App::needs_glass_pass() 填充：非玻璃皮肤且无插件材质时 bounds 在窗口外、
        // extra 为 0）。此时释放 WGC 会话和整屏帧池，省下十几 MB 私有数据与后台抓屏。
        let glass_active = params.extra[1] > 0.0 && params.extra[2] > 0.0 && params.bounds[0] > -9000.0;
        let mut residual_x = 0.0_f32;
        let mut residual_y = 0.0_f32;
        let mut size_mismatch = false;
        let mut screen_x = origin.0 as i32;
        let mut screen_y = origin.1 as i32;
        if !glass_active {
            self.release_wgc();
        } else {
        // 窗口所在屏变了（跨屏拖动）：WGC 会话必须重建，否则还抓旧屏。
        let current_origin = {
            use windows::Win32::Graphics::Gdi::{MonitorFromWindow, MONITOR_DEFAULTTONEAREST, GetMonitorInfoW, MONITORINFO};
            let m = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) };
            let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
            if unsafe { GetMonitorInfoW(m, &mut mi).as_bool() } { Some((mi.rcMonitor.left, mi.rcMonitor.top)) } else { None }
        };
        let monitor_changed = current_origin.is_some() && current_origin != self.wgc_monitor_origin;
        let now = std::time::Instant::now();
        // 懒启动：wgc 为空且没有挂起退避时立刻建；失败后等退避到期再重试。
        let need_initial = self.wgc.is_none() && !self.wgc_retry.pending();
        let epoch_changed = self.wgc.is_some()
            && (self.wgc_epoch != crate::wgc::topo_epoch() || monitor_changed);
        let retry_due = self.wgc_retry.due(now);
        // watchdog：稳定期外、会话已建立，但超过 1.5s 没抓到任何新帧 → 会话是
        // 「活着但不送帧」（稳定期中间建立的会话常这样），尺寸校验也无从触发，
        // 必须主动重建。社区 streaming 项目「重建后 confirm 新帧到达」同款。
        let frame_stalled = !crate::wgc::settling()
            && self.wgc.is_some()
            && self.wgc_last_frame_at.is_some_and(|t| now.duration_since(t) > std::time::Duration::from_millis(1500));
        if need_initial || epoch_changed || retry_due || frame_stalled {
            if frame_stalled && !epoch_changed && !retry_due {
                dlog("WGC no frame >1.5s, watchdog rebuild");
            }
            self.rebuild_wgc(hwnd);
        }
        // 裁剪纹理跟着画布尺寸走（画布尺寸来自 shader 的 extra.y/z，与 shader
        // sample_px 的翻转基准一致）。WGC 帧池仍为整屏，只往这张小纹理拷岛体区域。
        let crop_w = params.extra[1].max(1.0) as u32;
        let crop_h = params.extra[2].max(1.0) as u32;
        if !self.ensure_bg_texture(crop_w, crop_h) {
            dlog("glass bg crop texture recreate failed");
        }
        // WGC 抓屏（GPU 侧 CopySubresourceRegion）。稳定期内不抓过渡帧，沿用旧纹理；
        // app 层 paint_gpu_glass 同期回退纯色，看不到旧拓扑画面。
        // grab_into 每帧校验帧尺寸是否仍等于建池尺寸，不匹配会置 size_mismatch。
        let (cap_x, cap_y) = self.wgc_monitor_origin.unwrap_or((0, 0));
        let (cap_w, cap_h) = self.wgc.as_ref().map(|c| c.size()).unwrap_or((crop_w, crop_h));
        // 跨屏时必须用 Win32 ClientToScreen 取客户区原点：它和 GetMonitorInfoW
        // 的 rcMonitor 在同一线程/DPI 上下文里，跨不同缩放的显示器不会错位。
        // winit 的 inner_position 在跨屏拖拽当帧可能还是旧屏的换算值。
        use windows::Win32::Foundation::POINT;
        use windows::Win32::Graphics::Gdi::ClientToScreen;
        use windows::Win32::UI::WindowsAndMessaging::GetClientRect;
        let client_origin = unsafe {
            let mut rect = RECT::default();
            let mut pt = POINT { x: 0, y: 0 };
            (GetClientRect(hwnd, &mut rect).is_ok() && ClientToScreen(hwnd, &mut pt).as_bool())
                .then_some((pt.x, pt.y))
        };
        if monitor_changed {
            dlog(&format!("WGC screen origin={:?} client={:?} cap={:?}",
                          current_origin, client_origin, self.wgc_monitor_origin));
        }
        (screen_x, screen_y) = client_origin.unwrap_or((origin.0 as i32, origin.1 as i32));
        // 裁剪原点用窗口在抓屏中的局部坐标；窗口部分移出屏幕时夹到帧内。
        // 夹边后窗口原点不再等于纹理原点，残差必须交给 shader / 主题采样，
        // 否则第二屏上方/左侧会被夹掉的一截又当成有效内容 → 采样偏移。
        let raw_x = screen_x - cap_x;
        let raw_y = screen_y - cap_y;
        let crop_x = raw_x.clamp(0, cap_w.saturating_sub(crop_w) as i32) as u32;
        let crop_y = raw_y.clamp(0, cap_h.saturating_sub(crop_h) as i32) as u32;
        residual_x = (raw_x - crop_x as i32) as f32;
        residual_y = (raw_y - crop_y as i32) as f32;
        if monitor_changed || residual_x != 0.0 || residual_y != 0.0 {
            dlog(&format!("WGC crop {}x{} at ({},{}) raw=({},{}) residual=({},{}) in pool {}x{}",
                          crop_w, crop_h, crop_x, crop_y, raw_x, raw_y,
                          residual_x, residual_y, cap_w, cap_h));
        }
        if !crate::wgc::settling() {
            if let Some(wgc) = self.wgc.as_ref() {
                if wgc.grab_into(&self.ctx, &self.glass.bg_tex, (crop_x, crop_y, crop_w, crop_h)) {
                    self.wgc_ever_frame = true;
                    self.wgc_last_frame_at = Some(std::time::Instant::now());
                    // 磨砂态才需要 mip 链；普通透明态停在 LOD 0，不付 GenerateMips 的开销。
                    if params.look[0] > 4.0 * params.params[1] {
                        unsafe { self.ctx.GenerateMips(&self.glass.bg_srv); }
                    }
                }
                size_mismatch = wgc.take_size_mismatch();
            }
        }
        // 帧尺寸不匹配 → 重建（不等拓扑事件，社区 streaming 项目每帧校验同款）。
        // 走 retry_at 退避：中间态反复变尺寸时不会每帧重建（避免重建风暴）。
        if size_mismatch && !self.wgc_retry.pending() {
            self.wgc_retry.schedule(std::time::Instant::now());
        }
        // 主题亮度：从刚抓到的全屏帧里取「玻璃背后那块桌面」的实时亮度，
        // 500ms 节流读回。旧 wgpu 栈每帧抓屏时算，迁移后 D3D11 栈需在这里接上，
        // 否则 material 会被钉死在启动时的壁纸平均值（偏蓝、不透）。
        // params.bounds 是窗口内物理像素(y 从底)，换算成屏幕顶原点坐标作为采样框。
        if self.wgc_ever_frame && params.bounds[2] > 4.0 && params.bounds[3] > 4.0 {
            // bg_tex 现在只含岛体裁剪区；采样框直接用窗口内局部坐标（y 从顶），
            // 不再减 monitor origin。裁剪原点已经在上面夹进帧内。
            let bx = (params.bounds[0] - residual_x).clamp(0.0, crop_w as f32);
            let by = (crop_h as f32 - params.bounds[1] - params.bounds[3] - residual_y)
                .clamp(0.0, crop_h as f32);
            let bw = params.bounds[2].min(crop_w as f32 - bx);
            let bh = params.bounds[3].min(crop_h as f32 - by);
            // 采样框比玻璃略窄、全部夹在全屏帧内。分两段：上缘 35% 和内容区 65%。
            // 展开态下半部分才是文字/数据，上缘一小条亮区不该代表整块背景——
            // 两区亮度差超过阈值时由 effective_luma 让内容区优先。
            let sx = (bx + bw * 0.05) as i32;
            let sy = by.max(0.0) as i32;
            let ex = (bx + bw * 0.95) as i32;
            let top_h = (bh * 0.35).max(8.0).min(bh.max(8.0));
            let top_y = (by + top_h) as i32;
            let bottom_y = (by + bh.max(8.0)) as i32;
            let top = (sx, sy, ex.max(sx + 1), top_y.max(sy + 1));
            let content = (sx, top_y, ex.max(sx + 1), bottom_y.max(top_y + 1));
            crate::wgc::set_theme_rects(Some(top), Some(content));
            crate::wgc::sample_theme_luma_d3d11(
                &self.device, &self.ctx, &self.glass.bg_tex,
                0, 0, self.glass.bg_w as i32, self.glass.bg_h as i32,
            );
        }
        }
        // HLSL uniform：补上窗口原点与 flipY（WGC top-down）
        let mut u = *params;
        // WGC 帧与 D3D11 纹理同为 top-down（v=0 顶部），不要额外翻转 uv.y；
        // 窗口局部 y 已在 shader 的 sample_px 里按 extra.z 翻正。
        u.quad[0] = 0.0;
        // bg_tex 是裁剪后的纹理，shader 的 px 是窗口局部坐标。正常情况窗口原点
        // 就是纹理原点（残差 0）；窗口跨出显示器被夹边时，残差是窗口原点相对
        // 裁剪纹理原点的偏移，必须补回去，否则采样仍会偏。
        u.quad[1] = residual_x;
        u.quad[2] = residual_y;
        u.notch[3] = 1.0; // DComp 逐像素 alpha

        // 融球水滴：app 写窗口内逻辑点（顶原点），这里换成画布 device px。
        // 关键：shader 的 p.y 从底原点算（bounds 也做了 h-by 翻转），必须把 y 翻过来：
        //   dev_y = extra.z(画布物理高) - logic_y * ppp
        // 之前漏翻导致融球被画到窗口下方，屏幕上完全看不到。
        let (mb, mb2) = crate::gpu_glass_stub::metaball_snapshot();
        let mb_ppp = if u.params[1] > 0.0 { u.params[1] } else { 1.0 };
        let canvas_h = u.extra[2];
        u.meta = [mb[0] * mb_ppp, canvas_h - mb[1] * mb_ppp,
                  mb[2] * mb_ppp, mb[3] * mb_ppp];
        u.meta2 = [mb2[0] * mb_ppp, canvas_h - mb2[1] * mb_ppp, mb2[2], mb2[3]];

        // 更新窗口信息（位置/尺寸/DPI），供 egui 生成正确的 ViewportCommand。
        egui_winit::update_viewport_info(&mut self.viewport_info, &self.egui_ctx, window, false);
        // egui pass（ctx 先克隆，避免闭包内同时借用 self 与移动 run_ui）
        let ctx = self.egui_ctx.clone();
        self.wgsl_time = ctx.input(|i| i.time) as f32;
        // 抓屏纹理左上角的屏幕物理坐标（窗口客户区原点减夹边残差），
        // 对齐上游 Frame.capture.xy；不能直接用 winit 的 origin（跨屏/缩放时可能是旧值）。
        self.wgsl_origin = (screen_x as f32 - residual_x, screen_y as f32 - residual_y);
        // 同步探测：App 跑 UI 之前先把新激活/改参数的材质类型探好（离屏小 RT 覆盖率），
        // 这样当帧 UI 里的 effective_skin / PaintCallback 判断立即用上正确分类，不闪帧。
        #[cfg(feature="sdk-js")]
        {
            let ws = window.inner_size();
            self.probe_material_pre_ui(&u, (ws.width, ws.height));
        }
        let egui_output = ctx.run_ui(input, |ui| run_ui(&ctx, ui));
        // 子 viewport 的 immediate run_ui 嵌在上面这次 pass 里，会先 take_delta()
        // 取走 Context 级纹理增量（字体图集/新图标）。父窗口必须在本帧 Paint 之前
        // 把这些增量上传进共享 TexturePool，否则岛体文字/图标会空一帧。
        before_paint();
        // run_ui 之后统一刷新本帧快照：先岛体/形状/染色（收起动画时逐帧变的 body、
        // 肩部），再控件透镜。两者在 render 之前填都会读到上一帧，表现分别是玻璃边缘
        // 扫过常驻图标、以及宠物与时间之间残留一条透镜白边。
        refresh_glass_uniforms(&mut u);
        refresh_control_uniforms(&mut u);
        let platform = {
            let (ro, mut po, viewports) = super::renderer::split_output(egui_output);
            // 自研渲染循环不执行 PlatformOutput.commands：必须从本帧的 po 里摘出
            // hyperlink_to / ctx.open_url 产生的网址排队给外壳，否则插件里点常用网站
            // （画布 hit.open → ctx.open_url）和设置页链接都会被 egui_winit 静默丢弃。
            for url in crate::app::drain_open_url_commands(&mut po.commands) {
                crate::app::queue_open_url(url);
            }
            for text in crate::app::drain_copy_text_commands(&mut po.commands) {
                crate::clipboard::copy_text(&text);
            }
            // egui 输出在放大后的逻辑点里；egui_winit 期待原生逻辑点，换回去。
            scale_root_platform_output(&mut po, root_scale);
            // 记录 egui 请求的重绘间隔（岛仔隐藏态 1fps、常态按设置 fps）
            let mut d = std::time::Duration::ZERO;
            for (_, vo) in viewports.iter() { d = d.max(vo.repaint_delay); }
            self.repaint_delay = d;
            // 处理主窗口命令（OuterPosition/Visible/SetTheme 等）——egui_winit 的
            // handle_platform_output 只处理光标/剪贴板，窗口命令必须走这里。
            if let Some(vo) = viewports.get(&egui::ViewportId::ROOT) {
                egui_winit::process_viewport_commands(&ctx, &mut self.viewport_info,
                    vo.commands.clone(), window, &mut self.actions);
            }
            // 子 viewport 的窗口命令传出给 winit_runner 应用到子窗口（设置页 Visible(true)）。
            let child_cmds = viewports.iter()
                .filter(|(id, _)| **id != egui::ViewportId::ROOT)
                .map(|(id, vo)| (*id, vo.commands.clone()))
                .collect();
            let active = viewports.keys().copied().collect();
            self.egui_winit.as_mut().unwrap().handle_platform_output(window, po);
            (ro, child_cmds, active)
        };
        // 帧率统计
        self.frames += 1;
        let elapsed = self.last_report.elapsed().as_secs_f32();
        if elapsed >= 1.0 {
            self.fps = self.frames as f32 / elapsed;
            self.frames = 0;
            self.last_report = std::time::Instant::now();
        }
        let size = window.inner_size();
        let mut device_lost = false;
        let (mut ro, viewport_commands, active_viewports) = platform;

        if let Some(rt) = self.rt.clone() {
            unsafe {
                self.ctx.ClearRenderTargetView(&rt, &[0.0, 0.0, 0.0, 0.0]);
                self.ctx.OMSetRenderTargets(Some(&[Some(rt.clone())]), None);
            }
            self.draw_glass(size.width, size.height, &u);
            // P0 原型：材质 pass 的 PaintCallback 标记把 egui 形状流切成两段——
            // 先画「岛体底色及之前」，中间执行材质 pass，再画「内容及之后」，
            // 材质正好落在底色之上、文字/图标之下（符合材质规范绘制顺序）。
            #[cfg(feature="sdk-js")]
            let after = if crate::gpu_glass::material_via_callback() {
                crate::render::material_pass::take_split(&mut ro.shapes)
            } else {
                None
            };
            #[cfg(not(feature="sdk-js"))]
            let after: Option<Vec<egui::epaint::ClippedShape>> = None;
            match after {
                Some(after) => {
                    let ppp = ro.pixels_per_point;
                    let (before_len, after_len) = (ro.shapes.len(), after.len());
                    let second = super::renderer::RendererOutput {
                        textures_delta: Default::default(),
                        shapes: after,
                        pixels_per_point: ppp,
                    };
                    let _ = self.egui_renderer.borrow_mut().render(&self.ctx, &rt, &self.egui_ctx, ro);
                    #[cfg(feature="sdk-js")]
                    {
                        if self.material_split_gen != self.material_gen {
                            self.material_split_gen = self.material_gen;
                            dlog(&format!(
                                "[wgsl-mat] PaintCallback split: before={before_len} after={after_len} gen={}",
                                self.material_gen
                            ));
                        }
                        self.draw_material_pass_only(size.width, size.height);
                    }
                    if !second.shapes.is_empty() {
                        let _ = self.egui_renderer.borrow_mut().render(&self.ctx, &rt, &self.egui_ctx, second);
                    }
                }
                None => {
                    let _ = self.egui_renderer.borrow_mut().render(&self.ctx, &rt, &self.egui_ctx, ro);
                }
            }
            // Present 之前消费截图/剪贴板动作：FLIP_DISCARD 后缓冲内容失效。
            drain_actions(self.egui_winit.as_mut().unwrap(), &mut self.actions,
                &self.device, &self.ctx, Some(&rt), egui::ViewportId::ROOT);
            let present = unsafe { self.swap.Present(1, DXGI_PRESENT(0)) };
            // 显卡重置 / 远程桌面断开时 Present 会返回 DEVICE_REMOVED/RESET。
            // 旧代码把错误丢弃，结果是永久黑屏只能重启；这里上报让事件循环重建整条 D3D 栈。
            device_lost = present == DXGI_ERROR_DEVICE_REMOVED || present == DXGI_ERROR_DEVICE_RESET;
            if device_lost { dlog(&format!("Present failed: {present:?}; device lost")); }
            unsafe { let _ = self.dcomp._device.Commit(); }
        }
        FrameStats { fps: self.fps, wgc_live: self.wgc_ever_frame,
                     viewport_commands, active_viewports, device_lost }
    }

    /// 材质包 DXBC 变化时重建像素着色器；编译失败回退内置玻璃 pass。
    #[cfg(feature="sdk-js")]
    fn sync_material_shader(&mut self) {
        let Some((generation, dxbc, vs_dxbc, _, is_wgsl)) = crate::local_plugins::material_d3d11::snapshot() else {
            self.material_ps = None;
            self.material_vs = None;
            self.material_gen = 0;
            self.material_is_wgsl = false;
            self.material_theme_last = None;
            self.material_probe_gen = 0;
            self.material_probe_epoch = 0;
            crate::gpu_glass::clear_material_theme();
            crate::gpu_glass::clear_material_covers_body();
            return;
        };
        if generation == self.material_gen { return; }
        self.material_gen = generation;
        self.material_is_wgsl = is_wgsl;
        // 新材质：立刻重新采样其输出明暗与「是否自绘岛体」，不沿用上一个材质的结果。
        self.material_theme_last = None;
        self.material_probe_gen = 0;
        self.material_probe_epoch = 0;
        crate::gpu_glass::clear_material_covers_body();
        dlog(&format!("[wgsl-mat] sync_material_shader gen={generation} is_wgsl={is_wgsl} ps={} bytes vs={}",
            dxbc.len(), vs_dxbc.as_ref().map_or(0, |b| b.len())));
        unsafe {
            // WGSL 材质必须配套转译出的 daozai_vs（顶原点 uv），不能沿用底原点的内置 glass.vs。
            self.material_vs = None;
            self.material_ps = None;
            let mut vs_ok = !is_wgsl;
            if is_wgsl {
                if let Some(vs_bytes) = vs_dxbc.as_ref() {
                    let mut vs = None;
                    match self.device.CreateVertexShader(vs_bytes, None, Some(&mut vs)) {
                        Ok(()) => {
                            dlog("[wgsl-mat] CreateVertexShader OK");
                            self.material_vs = vs;
                            vs_ok = true;
                        }
                        Err(error) => dlog(&format!("material vertex shader FAILED: {error:?}")),
                    }
                }
            }
            let mut ps = None;
            match self.device.CreatePixelShader(&dxbc, None, Some(&mut ps)) {
                Ok(()) => {
                    dlog("[wgsl-mat] CreatePixelShader OK");
                    self.material_ps = ps;
                },
                Err(error) => {
                    dlog(&format!("material pixel shader FAILED: {error:?}"));
                    crate::gpu_glass::clear_material_theme();
                }
            }
            if !vs_ok || !is_wgsl || self.material_ps.is_none() {
                // 建 PS/VS 失败，或旧式 HLSL/DXBC 材质（没有 WGSL Frame 布局，当前栈画不出来）：
                // 标记不可用，让 App 回退基础皮肤，而不是落回内置玻璃 pass 顶替岛体。
                crate::local_plugins::material_d3d11::mark_unusable(generation);
                self.material_ps = None;
                self.material_vs = None;
            }
        }
    }

    /// 底座透镜材质（glass_lens.wgsl）DXBC 变化时重建 PS/VS。
    #[cfg(feature="sdk-js")]
    fn sync_base_shader(&mut self) {
        let Some((generation, dxbc, vs_dxbc, _, is_wgsl)) = crate::local_plugins::material_d3d11::base_snapshot() else {
            self.base_ps = None;
            self.base_vs = None;
            self.base_gen = 0;
            self.base_is_wgsl = false;
            return;
        };
        if generation == self.base_gen { return; }
        self.base_gen = generation;
        self.base_is_wgsl = is_wgsl;
        unsafe {
            self.base_vs = None;
            if let Some(vs_bytes) = vs_dxbc.as_ref() {
                let mut vs = None;
                if self.device.CreateVertexShader(vs_bytes, None, Some(&mut vs)).is_ok() {
                    self.base_vs = vs;
                }
            }
            let mut ps = None;
            match self.device.CreatePixelShader(&dxbc, None, Some(&mut ps)) {
                Ok(()) => { self.base_ps = ps; }
                Err(error) => {
                    dlog(&format!("base lens pixel shader FAILED: {error:?}"));
                    self.base_ps = None;
                }
            }
        }
    }

    /// 懒创建材质采样用的 1024×1024 staging 纹理（明暗采样与中心 alpha 探测共用）。
    #[cfg(feature="sdk-js")]
    fn ensure_theme_staging(&mut self) -> bool {
        if self.material_theme_staging.is_some() { return true; }
        let desc = D3D11_TEXTURE2D_DESC {
            Width: 1024, Height: 1024, MipLevels: 1, ArraySize: 1,
            Format: DXGI_FORMAT_R8G8B8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: D3D11_USAGE_STAGING, BindFlags: 0,
            CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32, MiscFlags: 0,
        };
        let mut staging = None;
        if unsafe { self.device.CreateTexture2D(&desc, None, Some(&mut staging)) }.is_err() { return false; }
        self.material_theme_staging = staging;
        self.material_theme_staging.is_some()
    }

    /// 懒创建离屏探测目标（彩色 RT + 回读暂存纹理），只在启用材质且需要探测时用。
    #[cfg(feature="sdk-js")]
    fn ensure_probe_targets(&mut self) -> bool {
        if self.probe_targets.is_some() { return true; }
        let desc = D3D11_TEXTURE2D_DESC {
            Width: PROBE_W, Height: PROBE_H, MipLevels: 1, ArraySize: 1,
            Format: DXGI_FORMAT_R8G8B8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: D3D11_BIND_RENDER_TARGET.0 as u32,
            CPUAccessFlags: 0, MiscFlags: 0,
        };
        let mut tex = None;
        if unsafe { self.device.CreateTexture2D(&desc, None, Some(&mut tex)) }.is_err() { return false; }
        let Some(tex) = tex else { return false; };
        let mut rtv = None;
        if unsafe { self.device.CreateRenderTargetView(&tex, None, Some(&mut rtv)) }.is_err() { return false; }
        let Some(rtv) = rtv else { return false; };
        let staging_desc = D3D11_TEXTURE2D_DESC {
            Width: PROBE_W, Height: PROBE_H, MipLevels: 1, ArraySize: 1,
            Format: DXGI_FORMAT_R8G8B8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: D3D11_USAGE_STAGING, BindFlags: 0,
            CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32, MiscFlags: 0,
        };
        let mut staging = None;
        if unsafe { self.device.CreateTexture2D(&staging_desc, None, Some(&mut staging)) }.is_err() { return false; }
        let Some(staging) = staging else { return false; };
        self.probe_targets = Some(ProbeTargets { tex, rtv, staging });
        true
    }

    /// 把一帧材质渲染到离屏小 RT 并读回逐像素 alpha（行优先、行 0 为顶部）。
    /// 全屏三角形按完整画布 uv 采样（`px = uv * capture.zw`），所以小 RT 就是整画布的
    /// 降采样；方法内自绑全套状态，结束后把渲染目标切回主后备缓冲（后续 pass 会重设
    /// 视口/scissor/着色器）。
    #[cfg(feature="sdk-js")]
    fn render_probe_alpha(&mut self, frame: &WgslFrame) -> Option<Vec<u8>> {
        if !self.ensure_probe_targets() { return None; }
        let (tex, rtv, staging) = {
            let t = self.probe_targets.as_ref()?;
            (t.tex.clone(), t.rtv.clone(), t.staging.clone())
        };
        let ps = self.material_ps.clone()?;
        let vs = self.material_vs.as_ref().unwrap_or(&self.glass.vs);
        unsafe {
            let ctx = &self.ctx;
            let mut mapped = std::mem::zeroed::<D3D11_MAPPED_SUBRESOURCE>();
            if ctx.Map(&self.glass.wgsl_frame_cbuf, 0, D3D11_MAP_WRITE_DISCARD, 0, Some(&mut mapped)).is_ok() {
                ptr::copy_nonoverlapping(frame as *const WgslFrame as *const u8,
                    mapped.pData as *mut u8, std::mem::size_of::<WgslFrame>());
                ctx.Unmap(&self.glass.wgsl_frame_cbuf, 0);
            }
            ctx.ClearRenderTargetView(&rtv, &[0.0, 0.0, 0.0, 0.0]);
            ctx.OMSetRenderTargets(Some(&[Some(rtv.clone())]), None);
            ctx.VSSetShader(vs, None);
            ctx.PSSetShader(&ps, None);
            ctx.PSSetConstantBuffers(0, Some(&[Some(self.glass.wgsl_frame_cbuf.clone())]));
            ctx.PSSetConstantBuffers(1, Some(&[Some(self.glass.plugin_cbuf.clone())]));
            ctx.PSSetShaderResources(1, Some(&[Some(self.glass.bg_srv.clone())]));
            let samplers = [None, None, Some(self.glass.sampler.clone())];
            ctx.PSSetSamplers(0, Some(&samplers));
            ctx.RSSetViewports(Some(&[D3D11_VIEWPORT {
                TopLeftX: 0.0, TopLeftY: 0.0, Width: PROBE_W as f32, Height: PROBE_H as f32,
                MinDepth: 0.0, MaxDepth: 1.0,
            }]));
            ctx.RSSetScissorRects(Some(&[RECT {
                left: 0, top: 0, right: PROBE_W as i32, bottom: PROBE_H as i32,
            }]));
            ctx.OMSetBlendState(&self.glass.blend, Some(&[0.0; 4]), u32::MAX);
            ctx.IASetPrimitiveTopology(D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            ctx.Draw(3, 0);
            ctx.CopyResource(&staging, &tex);
            let mut mapped = std::mem::zeroed::<D3D11_MAPPED_SUBRESOURCE>();
            if ctx.Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped)).is_err() {
                if let Some(rt) = self.rt.clone() { ctx.OMSetRenderTargets(Some(&[Some(rt)]), None); }
                return None;
            }
            let pitch = mapped.RowPitch as usize;
            let bytes = std::slice::from_raw_parts(mapped.pData.cast::<u8>(), pitch * PROBE_H as usize);
            let mut alphas = vec![0u8; (PROBE_W * PROBE_H) as usize];
            for y in 0..PROBE_H as usize {
                let line = &bytes[y * pitch..];
                for x in 0..PROBE_W as usize {
                    alphas[y * PROBE_W as usize + x] = line[x * 4 + 3];
                }
            }
            ctx.Unmap(&staging, 0);
            if let Some(rt) = self.rt.clone() { ctx.OMSetRenderTargets(Some(&[Some(rt)]), None); }
            Some(alphas)
        }
    }

    /// 用展开态/收起态两帧离屏探测材质类型并写回宿主标志；结束后恢复真实帧参数。
    /// 离屏探测不画到交换链，不污染当前帧画面，也不依赖每帧绘制流程。
    #[cfg(feature="sdk-js")]
    fn probe_and_classify(&mut self, expanded: &WgslFrame, collapsed: &WgslFrame,
                          body: [f32; 4], canvas: (f32, f32), epoch: u64,
                          restore: &WgslFrame) -> bool {
        let Some(a_exp) = self.render_probe_alpha(expanded) else { return false; };
        let Some(a_col) = self.render_probe_alpha(collapsed) else { return false; };
        // 恢复真实帧参数供本帧主 pass 使用。
        unsafe {
            let mut mapped = std::mem::zeroed::<D3D11_MAPPED_SUBRESOURCE>();
            if self.ctx.Map(&self.glass.wgsl_frame_cbuf, 0, D3D11_MAP_WRITE_DISCARD, 0, Some(&mut mapped)).is_ok() {
                ptr::copy_nonoverlapping(restore as *const WgslFrame as *const u8,
                    mapped.pData as *mut u8, std::mem::size_of::<WgslFrame>());
                self.ctx.Unmap(&self.glass.wgsl_frame_cbuf, 0);
            }
        }
        let cov_exp = probe_coverage(&a_exp, PROBE_W, PROBE_H, body, canvas);
        let cov_col = probe_coverage(&a_col, PROBE_W, PROBE_H, body, canvas);
        let (covers, covers_collapsed) = classify_material_coverage(cov_exp, cov_col);
        crate::gpu_glass::set_material_covers_body(covers);
        crate::gpu_glass::set_material_covers_collapsed(covers_collapsed);
        self.material_probe_gen = self.material_gen;
        self.material_probe_epoch = epoch;
        crate::wgc::log(&format!(
            "[wgsl-mat] probe coverage expanded={cov_exp:.2} collapsed={cov_col:.2} -> {}",
            if covers { "covers-body" } else if covers_collapsed { "overlay-covers-collapsed" } else { "overlay-only" }
        ));
        true
    }

    /// 清单声明了 `material.layer` 时直接采用声明分类（跳过离屏覆盖率探测）。
    /// 返回 true 表示已按声明分类并标记本 generation/epoch 已探测。
    #[cfg(feature="sdk-js")]
    fn apply_declared_layer(&mut self, epoch: u64) -> bool {
        let Some(code) = crate::local_plugins::material_d3d11::layer_hint() else { return false; };
        let (covers, covers_collapsed, name) = match code {
            1 => (true, false, "body"),
            2 => (false, false, "overlay"),
            3 => (false, true, "collapsed"),
            _ => return false,
        };
        crate::gpu_glass::set_material_covers_body(covers);
        crate::gpu_glass::set_material_covers_collapsed(covers_collapsed);
        self.material_probe_gen = self.material_gen;
        self.material_probe_epoch = epoch;
        crate::wgc::log(&format!("[wgsl-mat] layer declared={name}"));
        true
    }

    /// 同步探测：在 App 跑 UI 之前（或首帧玻璃 pass 之前）立即给新激活/改参数的材质分类。
    /// 之前分类要等一帧绘制完才生效，宿主那帧仍按旧类型画岛体 → 切换材质闪 1~2 帧。
    /// `win_size` 用于上一帧还没有玻璃几何快照时（比如从经典皮肤首次切到材质）构造
    /// 一个画布中心的典型岛体矩形，仅用于统计覆盖率，不参与真实绘制。
    #[cfg(feature="sdk-js")]
    pub fn probe_material_pre_ui(&mut self, params: &GlassParams, win_size: (u32, u32)) {
        self.sync_material_shader();
        if self.material_ps.is_none() || !self.material_is_wgsl { return; }
        if crate::gpu_glass::lens_hlsl() && !crate::gpu_glass::material_glass_under() { return; }
        let epoch = crate::local_plugins::material_d3d11::probe_epoch();
        if self.material_probe_gen == self.material_gen && self.material_probe_epoch == epoch { return; }
        if self.apply_declared_layer(epoch) { return; }
        let mut probe_u = *params;
        let invalid = probe_u.bounds[0] <= -9000.0 || probe_u.extra[1] <= 1.0 || probe_u.extra[2] <= 1.0
            || probe_u.bounds[2] <= 4.0 || probe_u.bounds[3] <= 4.0;
        if invalid {
            let cw = win_size.0.max(64) as f32;
            let ch = win_size.1.max(48) as f32;
            let bw = (cw * 0.85).max(32.0).min(cw);
            let bh = (ch * 0.50).max(24.0).min(ch);
            probe_u.bounds = [(cw - bw) * 0.5, (ch - bh) * 0.5, bw, bh];
            probe_u.extra = [bh.min(bw) * 0.5, cw, ch, 0.0];
            probe_u.params[1] = probe_u.params[1].max(0.1);
        }
        let plugin = crate::local_plugins::material_d3d11::active_params();
        let brightness = crate::gpu_glass::background_luma().clamp(0.0, 1.0);
        let frame = WgslFrame::from_glass(&probe_u, plugin, self.glass.bg_w, self.glass.bg_h,
            self.wgsl_time, self.wgsl_origin, 1.0, 0.0, 0.0, brightness);
        let mut expanded = frame;
        expanded.shape[1] = 1.0;
        let mut collapsed = frame;
        collapsed.shape[1] = 0.0;
        let canvas = (probe_u.extra[1], probe_u.extra[2]);
        let _ = self.probe_and_classify(&expanded, &collapsed, frame.body, canvas, epoch, &frame);
    }

    /// 材质渲染出的岛体明暗 → 主题色判定（文字/控件用白字还是深墨字）。
    ///
    /// 材质包（如黑曜石底的虹彩光浪）会覆盖掉壁纸采样得到的底色：亮壁纸上岛体仍是黑的，
    /// 若继续按壁纸亮度选深墨字就会黑字压黑底。这里在材质 pass 之后、egui 前景之前
    /// 读回岛体区域的实际像素，算 OKLab tone / WCAG luma 覆盖 background_tone/luma；
    /// 透明玻璃类材质透出壁纸时结果仍随壁纸变化，自动适配不受影响。
    #[cfg(feature="sdk-js")]
    fn sample_material_theme(&mut self, u: &GlassParams, win_w: u32, win_h: u32) {
        const INTERVAL_MS: u64 = 200;
        if self.material_theme_last.is_some_and(|t| t.elapsed().as_millis() < INTERVAL_MS as u128) {
            return;
        }
        self.material_theme_last = Some(std::time::Instant::now());
        let canvas_h = u.extra[2];
        let x0 = u.bounds[0].max(0.0).floor() as i32;
        let y0 = (canvas_h - u.bounds[1] - u.bounds[3]).max(0.0).floor() as i32;
        let x1 = (u.bounds[0] + u.bounds[2]).min(win_w as f32).ceil() as i32;
        let y1 = (canvas_h - u.bounds[1]).min(win_h as f32).ceil() as i32;
        let rw = (x1 - x0).min(1024);
        let rh = (y1 - y0).min(1024);
        if rw < 2 || rh < 2 { return; }
        // 懒创建一块 1024×1024 staging（足够容纳岛体采样区，只在首帧/尺寸变大时创建）。
        if !self.ensure_theme_staging() { return; }
        let Some(staging) = self.material_theme_staging.clone() else { return; };
        let backbuffer = match unsafe { self.swap.GetBuffer::<ID3D11Texture2D>(0) } {
            Ok(tex) => tex,
            Err(_) => return,
        };
        let region = D3D11_BOX {
            left: x0 as u32, top: y0 as u32,
            right: (x0 + rw) as u32, bottom: (y0 + rh) as u32,
            front: 0, back: 1,
        };
        unsafe {
            self.ctx.CopySubresourceRegion(&staging, 0, 0, 0, 0, &backbuffer, 0, Some(&region));
            let mut mapped = std::mem::zeroed::<D3D11_MAPPED_SUBRESOURCE>();
            if self.ctx.Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped)).is_err() { return; }
            let pitch = mapped.RowPitch as usize;
            let bytes = std::slice::from_raw_parts(mapped.pData.cast::<u8>(), pitch * rh as usize);
            // 抽样步长：整块最多约 4096 个样本，200ms 一次开销可忽略。
            let total = (rw as usize) * (rh as usize);
            let step = (total / 4096).max(1);
            // 与壁纸主题采样同口径：上缘 35%（刘海/状态区）+ 内容区 65%（文字/数据区）。
            let split = ((rh as f32 * 0.35).round() as usize).clamp(1, rh as usize - 1);
            let (mut top_tone, mut top_luma, mut top_n) = (0.0_f32, 0.0_f32, 0u32);
            let (mut body_tone, mut body_luma, mut body_n) = (0.0_f32, 0.0_f32, 0u32);
            let mut index = 0usize;
            for y in 0..rh as usize {
                let row = &bytes[y * pitch..y * pitch + rw as usize * 4];
                for x in 0..rw as usize {
                    index += 1;
                    if index % step != 0 { continue; }
                    let p = &row[x * 4..x * 4 + 4];
                    let a = p[3];
                    // 只统计不透明像素（岛体边缘 AA/岛外透明不计入底色）。
                    if a < 200 { continue; }
                    let af = a as f32 / 255.0;
                    let r = (p[0] as f32 / af).min(255.0) as u8;
                    let g = (p[1] as f32 / af).min(255.0) as u8;
                    let b = (p[2] as f32 / af).min(255.0) as u8;
                    let (t, l) = if y < split {
                        (&mut top_tone, &mut top_luma)
                    } else {
                        (&mut body_tone, &mut body_luma)
                    };
                    *t += crate::wgc::oklab_tone(r, g, b);
                    *l += crate::wgc::relative_luma(r, g, b);
                    if y < split { top_n += 1; } else { body_n += 1; }
                }
            }
            self.ctx.Unmap(&staging, 0);
            if crate::gpu_glass::material_covers_body() == Some(false) {
                // 仅外圈叠加的材质（跑马灯等）不决定岛体明暗：保留基础皮肤/壁纸的主题判定。
                crate::gpu_glass::clear_material_theme();
            } else if top_n + body_n > 0 {
                let (top_t, body_t) = if top_n > 0 {
                    (top_tone / top_n as f32, body_tone / body_n.max(1) as f32)
                } else { (body_tone / body_n.max(1) as f32, body_tone / body_n.max(1) as f32) };
                let (top_l, body_l) = if top_n > 0 {
                    (top_luma / top_n as f32, body_luma / body_n.max(1) as f32)
                } else { (body_luma / body_n.max(1) as f32, body_luma / body_n.max(1) as f32) };
                let tone = crate::wgc::effective_tone(top_t, body_t);
                let luma = crate::wgc::effective_luma(top_l, body_l);
                crate::gpu_glass::set_material_theme(tone, luma);
            }
        }
    }

    /// 诊断：读回背景纹理中心像素（BGRA），确认 WGC 抓屏内容是否写入。
    fn read_bg_center_pixel(&self) -> Option<[u8; 4]> {
        use windows::Win32::Graphics::Direct3D11::{
            D3D11_MAP_READ, D3D11_TEXTURE2D_DESC, D3D11_USAGE_STAGING,
            D3D11_CPU_ACCESS_READ,
        };
        let w = self.glass.bg_w;
        let h = self.glass.bg_h;
        if w == 0 || h == 0 { return None; }
        let desc = D3D11_TEXTURE2D_DESC {
            Width: w, Height: h, MipLevels: 1, ArraySize: 1,
            Format: windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: windows::Win32::Graphics::Dxgi::Common::DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: D3D11_USAGE_STAGING, BindFlags: 0,
            CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32, MiscFlags: 0,
        };
        let mut staging = None;
        unsafe { self.device.CreateTexture2D(&desc, None, Some(&mut staging)).ok()?; }
        let staging = staging?;
        unsafe { self.ctx.CopyResource(&staging, &self.glass.bg_tex); }
        let mut mapped = unsafe { std::mem::zeroed::<windows::Win32::Graphics::Direct3D11::D3D11_MAPPED_SUBRESOURCE>() };
        unsafe { self.ctx.Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped)).ok()?; }
        let pitch = mapped.RowPitch as usize;
        let row = (h / 2) as usize;
        let col = (w / 2) as usize;
        let pixel = unsafe { std::slice::from_raw_parts(mapped.pData.cast::<u8>().add(row * pitch), pitch) };
        let out = [pixel[col * 4], pixel[col * 4 + 1], pixel[col * 4 + 2], pixel[col * 4 + 3]];
        unsafe { self.ctx.Unmap(&staging, 0); }
        Some(out)
    }

    fn draw_glass(&mut self, win_w: u32, win_h: u32, u: &GlassParams) {
        #[cfg(feature="sdk-js")]
        {
            self.sync_material_shader();
            self.sync_base_shader();
        }
        #[cfg(feature="sdk-js")]
        let mut real_frame: Option<WgslFrame> = None;
        #[cfg(feature="sdk-js")]
        let mut base_frame: Option<WgslFrame> = None;
        unsafe {
            let mut mapped = std::mem::zeroed::<D3D11_MAPPED_SUBRESOURCE>();
            if self.ctx.Map(&self.glass.cbuf, 0, D3D11_MAP_WRITE_DISCARD, 0, Some(&mut mapped)).is_ok() {
                ptr::copy_nonoverlapping(u as *const GlassParams as *const u8,
                    mapped.pData as *mut u8, std::mem::size_of::<GlassParams>());
                self.ctx.Unmap(&self.glass.cbuf, 0);
            }
            #[cfg(feature="sdk-js")]
            {
                let values = crate::local_plugins::material_d3d11::active_params();
                let mut mapped = std::mem::zeroed::<D3D11_MAPPED_SUBRESOURCE>();
                if self.ctx.Map(&self.glass.plugin_cbuf, 0, D3D11_MAP_WRITE_DISCARD, 0, Some(&mut mapped)).is_ok() {
                    ptr::copy_nonoverlapping(values.as_ptr() as *const u8,
                        mapped.pData as *mut u8, values.len() * std::mem::size_of::<f32>());
                    self.ctx.Unmap(&self.glass.plugin_cbuf, 0);
                }
            }
            #[cfg(feature="sdk-js")]
            let wgsl_material = self.material_is_wgsl && self.material_ps.is_some()
                && (!crate::gpu_glass::lens_hlsl() || crate::gpu_glass::material_glass_under());
            #[cfg(feature="sdk-js")]
            if wgsl_material {
                // WGSL 转译 shader 用上游 Frame 布局：b0=Frame, b1=plugin,
                // t1=backdrop, s2=sampler。填 Frame cbuffer（顶原点坐标）。
                let plugin = crate::local_plugins::material_d3d11::active_params();
                // 展开动效状态（对齐上游 Motion::sample_expansion）：速度 + 指数衰减形变。
                let dt = if self.wgsl_last_time < 0.0 { 0.016 }
                    else { (self.wgsl_time - self.wgsl_last_time).clamp(0.001, 0.1) };
                self.wgsl_last_time = self.wgsl_time;
                let expansion = crate::gpu_glass::uniforms().expansion.clamp(0.0, 1.0);
                let speed = self.wgsl_prev_expansion.replace(expansion)
                    .map_or(0.0, |prev| (expansion - prev) / dt);
                self.wgsl_morph = (self.wgsl_morph * 0.74_f32.powf(dt * 60.0))
                    .max((speed.abs() * 0.30).min(1.0));
                let brightness = crate::gpu_glass::background_luma().clamp(0.0, 1.0);
                let frame = WgslFrame::from_glass(u, plugin, self.glass.bg_w, self.glass.bg_h,
                    self.wgsl_time, self.wgsl_origin, expansion, speed, self.wgsl_morph, brightness);
                if self.base_ps.is_some() && self.base_is_wgsl {
                    // 玻璃透镜底座：参数用 base 材质的（玻璃透镜 param(0)=棚灯动画开关）。
                    let bp = crate::local_plugins::material_d3d11::base_params();
                    base_frame = Some(WgslFrame::from_glass(u, bp, self.glass.bg_w, self.glass.bg_h,
                        self.wgsl_time, self.wgsl_origin, expansion, speed, self.wgsl_morph, brightness));
                }
                // 参数改变可能切换覆盖语义（例如某个设置决定是否盖住岛体），也要重探。
                // 同步探测：若 pre-UI 阶段没探成（例如首帧没有有效几何快照），这里用真实帧
                // 在主 pass 之前补一次离屏探测（不画交换链）。
                let epoch = crate::local_plugins::material_d3d11::probe_epoch();
                if self.material_probe_gen != self.material_gen || self.material_probe_epoch != epoch {
                    if !self.apply_declared_layer(epoch) {
                        let mut probe_expanded = frame;
                        probe_expanded.shape[1] = 1.0;
                        let mut probe_collapsed = frame;
                        probe_collapsed.shape[1] = 0.0;
                        let canvas = (u.extra[1], u.extra[2]);
                        let _ = self.probe_and_classify(&probe_expanded, &probe_collapsed, frame.body, canvas, epoch, &frame);
                    }
                }
                real_frame = Some(frame);
                // 诊断：前 10 秒每秒打一帧（首帧参数未就绪，需看稳定态）。
                let diag_due = self.wgsl_time - self.diag_last_t >= 1.0 && self.diag_frame_count < 12;
                if diag_due {
                    self.diag_last_t = self.wgsl_time;
                    self.diag_frame_count += 1;
                    // 直接复算材质的关键判定，日志一眼看出走哪个分支。
                    let exp_t = frame.shape[1].clamp(0.0, 1.0);
                    let smoothstep = |e0: f32, e1: f32, x: f32| {
                        let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
                        t * t * (3.0 - 2.0 * t)
                    };
                    let expand_mix = smoothstep(0.05, 0.65, exp_t);
                    let line = format!(
                        "[wgsl-mat] FRAME t={:.1} bg={}x{} cap={:?} body={:?} shape={:?} notch={:?} env={:?} tex={:?} motion={:?} ppp={:.2} exp_t={:.3} expand_mix={:.3}\n",
                        self.wgsl_time, self.glass.bg_w, self.glass.bg_h,
                        frame.capture, frame.body, frame.shape, frame.notch,
                        frame.env, frame.tex, frame.motion,
                        frame.env[2], exp_t, expand_mix
                    );
                    use std::io::Write;
                    let path = crate::model::config_dir().join("diagnostics").join("wgsl-mat.log");
                    let _ = std::fs::create_dir_all(path.parent().unwrap());
                    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&path) {
                        let _ = f.write_all(line.as_bytes());
                    }
                    // 读回 bg_tex 中心像素，确认背景纹理是否真的有抓屏内容。
                    let px_sample = self.read_bg_center_pixel();
                    let _ = std::fs::OpenOptions::new().create(true).append(true).open(&path)
                        .and_then(|mut f| std::io::Write::write_fmt(&mut f,
                            format_args!("[wgsl-mat]   bg_center_pixel={:?}\n", px_sample)));
                }
                let mut mapped = std::mem::zeroed::<D3D11_MAPPED_SUBRESOURCE>();
                if self.ctx.Map(&self.glass.wgsl_frame_cbuf, 0, D3D11_MAP_WRITE_DISCARD, 0, Some(&mut mapped)).is_ok() {
                    ptr::copy_nonoverlapping(&frame as *const WgslFrame as *const u8,
                        mapped.pData as *mut u8, std::mem::size_of::<WgslFrame>());
                    self.ctx.Unmap(&self.glass.wgsl_frame_cbuf, 0);
                }
            }
            let ctx = &self.ctx;
            #[cfg(feature="sdk-js")]
            {
                // 材质路径（WGSL 材质 pass）没有 HLSL 玻璃 pass 的外圈投影。
                // 这里借内置 glass.ps 的 shadow-only 模式（lightcfg.y=1：岛内 discard、
                // 只画岛体外多层落影）补画投影，然后再画材质本体（岛体外透明，不覆盖阴影）。
                // 完整 HLSL 底座路径（叠加材质+液态玻璃，lightcfg.y=0）已含投影，跳过。
                let full_hlsl_under = crate::gpu_glass::material_glass_under() && self.base_ps.is_none();
                if wgsl_material && !full_hlsl_under && u.lightcfg[2] > 0.01 {
                    // 临时把 glass.cbuf 的 lightcfg.y 改成 1（shadow-only）；画完恢复为 0。
                    let mut shadow_u = *u;
                    shadow_u.lightcfg[1] = 1.0;
                    let mut mapped = std::mem::zeroed::<D3D11_MAPPED_SUBRESOURCE>();
                    if self.ctx.Map(&self.glass.cbuf, 0, D3D11_MAP_WRITE_DISCARD, 0, Some(&mut mapped)).is_ok() {
                        ptr::copy_nonoverlapping(&shadow_u as *const GlassParams as *const u8,
                            mapped.pData as *mut u8, std::mem::size_of::<GlassParams>());
                        self.ctx.Unmap(&self.glass.cbuf, 0);
                    }
                    ctx.VSSetShader(&self.glass.vs, None);
                    ctx.PSSetShader(&self.glass.ps, None);
                    ctx.PSSetConstantBuffers(0, Some(&[Some(self.glass.cbuf.clone())]));
                    ctx.PSSetShaderResources(0, Some(&[Some(self.glass.bg_srv.clone())]));
                    ctx.PSSetSamplers(0, Some(&[Some(self.glass.sampler.clone())]));
                    // 本 pass 自包含渲染状态（后续材质 pass 会重设，互不依赖）。
                    ctx.RSSetViewports(Some(&[D3D11_VIEWPORT {
                        TopLeftX: 0.0, TopLeftY: 0.0, Width: win_w as f32, Height: win_h as f32,
                        MinDepth: 0.0, MaxDepth: 1.0,
                    }]));
                    ctx.RSSetScissorRects(Some(&[RECT {
                        left: 0, top: 0, right: win_w as i32, bottom: win_h as i32,
                    }]));
                    ctx.OMSetBlendState(&self.glass.blend, Some(&[0.0; 4]), u32::MAX);
                    ctx.IASetPrimitiveTopology(D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
                    ctx.Draw(3, 0);
                    // 恢复 lightcfg.y=0，避免影响本帧后续可能的 HLSL 底座绘制。
                    let mut mapped = std::mem::zeroed::<D3D11_MAPPED_SUBRESOURCE>();
                    if self.ctx.Map(&self.glass.cbuf, 0, D3D11_MAP_WRITE_DISCARD, 0, Some(&mut mapped)).is_ok() {
                        ptr::copy_nonoverlapping(u as *const GlassParams as *const u8,
                            mapped.pData as *mut u8, std::mem::size_of::<GlassParams>());
                        self.ctx.Unmap(&self.glass.cbuf, 0);
                    }
                }
            }
            #[cfg(feature="sdk-js")]
            let vs = if wgsl_material { self.material_vs.as_ref().unwrap_or(&self.glass.vs) } else { &self.glass.vs };
            #[cfg(not(feature="sdk-js"))]
            let vs = &self.glass.vs;
            ctx.VSSetShader(vs, None);
            // 玻璃透镜走 HLSL 预编译 PS（与液态玻璃同路径，统一 cbuffer/采样/投影）。
            // 有 WGSL 材质（叠加材质）时主 pass 画材质，底座 pass 画 lens_ps（见下方 under 分支）。
            let lens_hlsl = crate::gpu_glass::lens_hlsl();
            // lens 家族各自走独立预编译 PS（玻璃透镜/长虹玻璃/熔岩灯/霓虹灯管/冰晶霜花/湖面水波），
            // 由 app 每帧按 SkinSpec.shader 写入编码；它们复用 lens_hlsl 的投影/材质底座语义。
            let lens_ps = match crate::gpu_glass::skin_hlsl() {
                2 => &self.glass.fluted_ps,
                3 => &self.glass.lava_ps,
                4 => &self.glass.neon_ps,
                5 => &self.glass.frost_ps,
                6 => &self.glass.ripple_ps,
                _ => &self.glass.lens_ps,
            };
            #[cfg(feature="sdk-js")]
            let ps = if wgsl_material { self.material_ps.as_ref().unwrap() }
                     else if lens_hlsl { lens_ps } else { &self.glass.ps };
            #[cfg(not(feature="sdk-js"))]
            let ps = if lens_hlsl { lens_ps } else { &self.glass.ps };
            ctx.PSSetShader(ps, None);
            #[cfg(feature="sdk-js")]
            if wgsl_material {
                ctx.PSSetConstantBuffers(0, Some(&[Some(self.glass.wgsl_frame_cbuf.clone())]));
            } else {
                ctx.PSSetConstantBuffers(0, Some(&[Some(self.glass.cbuf.clone())]));
            }
            #[cfg(not(feature="sdk-js"))]
            ctx.PSSetConstantBuffers(0, Some(&[Some(self.glass.cbuf.clone())]));
            ctx.PSSetConstantBuffers(1, Some(&[Some(self.glass.plugin_cbuf.clone())]));
            #[cfg(feature="sdk-js")]
            if wgsl_material {
                // WGSL prelude: backdrop=t1, backdrop_sampler=s2。
                // PSSetShaderResources(start=1, [x]) → x 落在 t1（数组第0个对应起始槽）。
                // 之前写成 [None, bg] 从 1 起 → bg 落到 t2、t1 为空 → 采样到空纹理全黑。
                ctx.PSSetShaderResources(1, Some(&[Some(self.glass.bg_srv.clone())]));
                let samplers = [None, None, Some(self.glass.sampler.clone())];
                ctx.PSSetSamplers(0, Some(&samplers));
            } else {
                ctx.PSSetShaderResources(0, Some(&[Some(self.glass.bg_srv.clone())]));
                ctx.PSSetSamplers(0, Some(&[Some(self.glass.sampler.clone())]));
            }
            #[cfg(not(feature="sdk-js"))]
            {
                ctx.PSSetShaderResources(0, Some(&[Some(self.glass.bg_srv.clone())]));
                ctx.PSSetSamplers(0, Some(&[Some(self.glass.sampler.clone())]));
            }
            ctx.RSSetViewports(Some(&[D3D11_VIEWPORT {
                TopLeftX: 0.0, TopLeftY: 0.0, Width: win_w as f32, Height: win_h as f32,
                MinDepth: 0.0, MaxDepth: 1.0,
            }]));
            // egui renderer 每画一个 mesh 都会 RSSetScissorRects 到该 mesh 的 clip_rect，
            // 且这个状态跨 pass / 跨帧持续有效。glass pass 画全屏三角形前必须把 scissor
            // 重置成整个 RT，否则会被上一帧 egui 最后一个 mesh 的小 clip 裁掉——表现为
            // 某些页面（最后一个 mesh 的 clip 偏小，如新建日程表单）玻璃整层消失。
            ctx.RSSetScissorRects(Some(&[RECT {
                left: 0, top: 0, right: win_w as i32, bottom: win_h as i32,
            }]));
            ctx.OMSetBlendState(&self.glass.blend, Some(&[0.0; 4]), u32::MAX);
            ctx.IASetPrimitiveTopology(D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            #[cfg(feature="sdk-js")]
            if wgsl_material && crate::gpu_glass::material_glass_under() {
                if let (Some(base_ps), Some(base)) = (self.base_ps.as_ref(), base_frame.as_ref()) {
                    // 叠加型材质 + 玻璃透镜皮肤：底座用内置玻璃透镜材质（glass_lens.wgsl），
                    // 再让插件材质以预乘 alpha 叠在外圈上。
                    let mut mapped = std::mem::zeroed::<D3D11_MAPPED_SUBRESOURCE>();
                    if self.ctx.Map(&self.glass.wgsl_frame_cbuf, 0, D3D11_MAP_WRITE_DISCARD, 0, Some(&mut mapped)).is_ok() {
                        ptr::copy_nonoverlapping(base as *const WgslFrame as *const u8,
                            mapped.pData as *mut u8, std::mem::size_of::<WgslFrame>());
                        self.ctx.Unmap(&self.glass.wgsl_frame_cbuf, 0);
                    }
                    let bp = crate::local_plugins::material_d3d11::base_params();
                    let mut mapped = std::mem::zeroed::<D3D11_MAPPED_SUBRESOURCE>();
                    if self.ctx.Map(&self.glass.plugin_cbuf, 0, D3D11_MAP_WRITE_DISCARD, 0, Some(&mut mapped)).is_ok() {
                        ptr::copy_nonoverlapping(bp.as_ptr() as *const u8,
                            mapped.pData as *mut u8, bp.len() * std::mem::size_of::<f32>());
                        self.ctx.Unmap(&self.glass.plugin_cbuf, 0);
                    }
                    ctx.VSSetShader(self.base_vs.as_ref().unwrap_or(&self.glass.vs), None);
                    ctx.PSSetShader(base_ps, None);
                    ctx.PSSetConstantBuffers(0, Some(&[Some(self.glass.wgsl_frame_cbuf.clone())]));
                    ctx.PSSetConstantBuffers(1, Some(&[Some(self.glass.plugin_cbuf.clone())]));
                    ctx.PSSetShaderResources(1, Some(&[Some(self.glass.bg_srv.clone())]));
                    let samplers = [None, None, Some(self.glass.sampler.clone())];
                    ctx.PSSetSamplers(0, Some(&samplers));
                    ctx.Draw(3, 0);
                    // 恢复叠加材质 pass：frame / plugin 参数写回当前材质。
                    if let Some(real) = real_frame.as_ref() {
                        let mut mapped = std::mem::zeroed::<D3D11_MAPPED_SUBRESOURCE>();
                        if self.ctx.Map(&self.glass.wgsl_frame_cbuf, 0, D3D11_MAP_WRITE_DISCARD, 0, Some(&mut mapped)).is_ok() {
                            ptr::copy_nonoverlapping(real as *const WgslFrame as *const u8,
                                mapped.pData as *mut u8, std::mem::size_of::<WgslFrame>());
                            self.ctx.Unmap(&self.glass.wgsl_frame_cbuf, 0);
                        }
                    }
                    let overlay = crate::local_plugins::material_d3d11::active_params();
                    let mut mapped = std::mem::zeroed::<D3D11_MAPPED_SUBRESOURCE>();
                    if self.ctx.Map(&self.glass.plugin_cbuf, 0, D3D11_MAP_WRITE_DISCARD, 0, Some(&mut mapped)).is_ok() {
                        ptr::copy_nonoverlapping(overlay.as_ptr() as *const u8,
                            mapped.pData as *mut u8, overlay.len() * std::mem::size_of::<f32>());
                        self.ctx.Unmap(&self.glass.plugin_cbuf, 0);
                    }
                } else {
                    // 叠加型材质 + 玻璃底座：先画内置 HLSL 玻璃 pass（岛体/阴影/控件透镜），
                    // 再让材质 pass 以预乘 alpha 叠在外圈上。玻璃透镜底座用 lens_ps。
                    ctx.VSSetShader(&self.glass.vs, None);
                    let base_ps = if lens_hlsl { lens_ps } else { &self.glass.ps };
                    ctx.PSSetShader(base_ps, None);
                    ctx.PSSetConstantBuffers(0, Some(&[Some(self.glass.cbuf.clone())]));
                    ctx.PSSetConstantBuffers(1, Some(&[Some(self.glass.plugin_cbuf.clone())]));
                    ctx.PSSetShaderResources(0, Some(&[Some(self.glass.bg_srv.clone())]));
                    ctx.PSSetSamplers(0, Some(&[Some(self.glass.sampler.clone())]));
                    ctx.Draw(3, 0);
                }
                // 恢复材质 pass 绑定。
                ctx.VSSetShader(vs, None);
                ctx.PSSetShader(ps, None);
                ctx.PSSetConstantBuffers(0, Some(&[Some(self.glass.wgsl_frame_cbuf.clone())]));
                ctx.PSSetConstantBuffers(1, Some(&[Some(self.glass.plugin_cbuf.clone())]));
                ctx.PSSetShaderResources(1, Some(&[Some(self.glass.bg_srv.clone())]));
                let samplers = [None, None, Some(self.glass.sampler.clone())];
                ctx.PSSetSamplers(0, Some(&samplers));
            }
            // 外圈叠加材质 + egui 自绘岛体的皮肤：材质 pass 由 PaintCallback 标记在
            // 两段 egui 绘制之间执行（见 render() 与 draw_material_pass_only），
            // draw_glass 内不再画，避免重复叠加/层级错误。
            if !crate::gpu_glass::material_via_callback() {
                ctx.Draw(3, 0);
            }
        }
        #[cfg(feature="sdk-js")]
        if self.material_ps.is_some() {
            self.sample_material_theme(u, win_w, win_h);
        }
    }

    /// 只画材质 pass（不画底座、不画投影）。在 egui 响应的 PaintCallback 切分点/
    /// GPU 底座之后调用；调用方保证 viewport/scissor 状态可被本函数覆盖。
    #[cfg(feature="sdk-js")]
    fn draw_material_pass_only(&mut self, win_w: u32, win_h: u32) {
        if !self.material_is_wgsl { return; }
        let Some(ps) = self.material_ps.as_ref() else { return; };
        unsafe {
            let ctx = &self.ctx;
            let vs = self.material_vs.as_ref().unwrap_or(&self.glass.vs);
            ctx.VSSetShader(vs, None);
            ctx.PSSetShader(ps, None);
            ctx.PSSetConstantBuffers(0, Some(&[Some(self.glass.wgsl_frame_cbuf.clone())]));
            ctx.PSSetConstantBuffers(1, Some(&[Some(self.glass.plugin_cbuf.clone())]));
            ctx.PSSetShaderResources(1, Some(&[Some(self.glass.bg_srv.clone())]));
            let samplers = [None, None, Some(self.glass.sampler.clone())];
            ctx.PSSetSamplers(0, Some(&samplers));
            ctx.RSSetViewports(Some(&[D3D11_VIEWPORT {
                TopLeftX: 0.0, TopLeftY: 0.0, Width: win_w as f32, Height: win_h as f32,
                MinDepth: 0.0, MaxDepth: 1.0,
            }]));
            // egui 逐个 mesh 设置过 scissor，必须重置为整窗，否则只画到最后一个小 clip 里。
            ctx.RSSetScissorRects(Some(&[RECT {
                left: 0, top: 0, right: win_w as i32, bottom: win_h as i32,
            }]));
            ctx.OMSetBlendState(&self.glass.blend, Some(&[0.0; 4]), u32::MAX);
            ctx.IASetPrimitiveTopology(D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            ctx.Draw(3, 0);
        }
    }
}

/// 轻量子窗口渲染器：普通 egui 窗口（设置页/邮件阅读器等独立 viewport），
/// 无 WGC 玻璃，用不透明 clear（或按 builder.transparent 决定）。
pub struct PlainWindow {
    device: ID3D11Device,
    ctx: ID3D11DeviceContext,
    swap: IDXGISwapChain1,
    rt: Option<ID3D11RenderTargetView>,
    pub egui_winit: egui_winit::State,
    /// 与主窗口共享（字体图集单例）；每窗口独立 Renderer 会导致纹理越界闪退。
    renderer: Rc<RefCell<Renderer>>,
    pub transparent: bool,
    pub viewport_info: egui::ViewportInfo,
    pub actions: Vec<egui_winit::ActionRequested>,
}

impl PlainWindow {
    pub fn new(window: &winit::window::Window, egui_ctx: &egui::Context, transparent: bool,
               device: ID3D11Device, ctx: ID3D11DeviceContext,
               renderer: Rc<RefCell<Renderer>>) -> windows::core::Result<Self> {
        use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
        let RawWindowHandle::Win32(h) = window.window_handle().unwrap().as_raw() else {
            return Err(windows::core::Error::from_hresult(windows::Win32::Foundation::E_FAIL));
        };
        let size = window.inner_size();
        // 从共享 device 取它所属的 factory，保证 swapchain 与主窗口同 adapter。
        let dxgi_device: IDXGIDevice = device.cast()?;
        let adapter: IDXGIAdapter = unsafe { dxgi_device.GetAdapter()? };
        let factory: IDXGIFactory2 = unsafe { adapter.GetParent()? };
        let desc = DXGI_SWAP_CHAIN_DESC1 {
            Width: size.width, Height: size.height,
            Format: DXGI_FORMAT_R8G8B8A8_UNORM, Stereo: BOOL(0),
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT, BufferCount: 2,
            Scaling: DXGI_SCALING_STRETCH, SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD,
            AlphaMode: if transparent { DXGI_ALPHA_MODE_PREMULTIPLIED } else { DXGI_ALPHA_MODE_IGNORE },
            Flags: 0,
        };
        // 普通子窗口用 Hwnd swapchain（不需 DComp）；透明用 no_redirection + premultiplied。
        let swap: IDXGISwapChain1 = unsafe { factory.CreateSwapChainForHwnd(
            &device, HWND(h.hwnd.get() as _), &desc, None, None)? };
        let tex = unsafe { swap.GetBuffer::<ID3D11Texture2D>(0)? };
        let mut rt = None;
        unsafe { device.CreateRenderTargetView(&tex, None, Some(&mut rt))? };
        let egui_winit = egui_winit::State::new(egui_ctx.clone(), egui_ctx.viewport_id(), window, None, None, None);
        Ok(Self { device, ctx, swap, rt, egui_winit, renderer, transparent, viewport_info: egui::ViewportInfo::default(), actions: Vec::new() })
    }

    pub fn resize(&mut self, w: u32, h: u32) {
        if w == 0 || h == 0 { return; }
        self.rt.take();
        unsafe { let _ = self.swap.ResizeBuffers(2, w, h, DXGI_FORMAT_R8G8B8A8_UNORM, DXGI_SWAP_CHAIN_FLAG(0)); }
        let tex = unsafe { self.swap.GetBuffer::<ID3D11Texture2D>(0) };
        if let Ok(tex) = tex {
            let mut rt = None;
            unsafe { let _ = self.device.CreateRenderTargetView(&tex, None, Some(&mut rt)); }
            self.rt = rt;
        }
    }

    pub fn on_event(&mut self, window: &winit::window::Window, event: &winit::event::WindowEvent) -> bool {
        let resp = self.egui_winit.on_window_event(window, event);
        if !resp.consumed {
            if let winit::event::WindowEvent::Resized(s) = event { self.resize(s.width, s.height); }
        }
        resp.repaint
    }

    /// immediate viewport：主窗口 run_ui 时已同步跑过子窗口 UI（借 app），
    /// 这里只负责把拿到的 FullOutput 画出来 + 处理窗口命令。
    pub fn paint_output(&mut self, window: &winit::window::Window, egui_ctx: &egui::Context,
                        viewport_id: egui::ViewportId, output: egui::FullOutput) {
        egui_winit::update_viewport_info(&mut self.viewport_info, egui_ctx, window, false);
        let (ro, mut po, viewports) = super::renderer::split_output(output);
        // egui-winit 未启用 webbrowser feature，OpenUrl 会被它静默吞掉；先摘出来排队。
        for url in crate::app::drain_open_url_commands(&mut po.commands) {
            crate::app::queue_open_url(url);
        }
        for text in crate::app::drain_copy_text_commands(&mut po.commands) {
            crate::clipboard::copy_text(&text);
        }
        if let Some(vo) = viewports.get(&viewport_id) {
            egui_winit::process_viewport_commands(egui_ctx, &mut self.viewport_info,
                vo.commands.clone(), window, &mut self.actions);
        }
        self.egui_winit.handle_platform_output(window, po);
        if let Some(rt) = self.rt.clone() {
            unsafe {
                self.ctx.OMSetRenderTargets(Some(&[Some(rt.clone())]), None);
                let clear = if self.transparent { [0.0, 0.0, 0.0, 0.0] } else { [0.1, 0.1, 0.12, 1.0] };
                self.ctx.ClearRenderTargetView(&rt, &clear);
            }
            let _ = self.renderer.borrow_mut().render(&self.ctx, &rt, egui_ctx, ro);
            drain_actions(&mut self.egui_winit, &mut self.actions, &self.device,
                &self.ctx, Some(&rt), viewport_id);
            unsafe { let _ = self.swap.Present(1, DXGI_PRESENT(0)); }
        }
    }

    /// 渲染子 viewport 的 UI。
    pub fn render(&mut self, window: &winit::window::Window, egui_ctx: &egui::Context,
                  mut input: egui::RawInput, viewport_id: egui::ViewportId,
                  mut run_ui: impl FnMut(&mut egui::Ui)) {
        // 子 viewport 的输入必须带自己的 viewport_id，否则 egui 当成 ROOT。
        input.viewport_id = viewport_id;
        egui_winit::update_viewport_info(&mut self.viewport_info, egui_ctx, window, false);
        let output = egui_ctx.run_ui(input, |ui| run_ui(ui));
        let (ro, mut po, viewports) = super::renderer::split_output(output);
        // 自研渲染循环不执行 OpenUrl/CopyText 命令：子 viewport 里点开的插件链接
        // （如常用网站插件的画布 hit.open）必须在这里摘出排队，否则被 egui_winit 静默丢弃。
        for url in crate::app::drain_open_url_commands(&mut po.commands) {
            crate::app::queue_open_url(url);
        }
        for text in crate::app::drain_copy_text_commands(&mut po.commands) {
            crate::clipboard::copy_text(&text);
        }
        if let Some(vo) = viewports.get(&viewport_id) {
            egui_winit::process_viewport_commands(egui_ctx, &mut self.viewport_info,
                vo.commands.clone(), window, &mut self.actions);
        }
        self.egui_winit.handle_platform_output(window, po);
        let size = window.inner_size();
        if let Some(rt) = self.rt.clone() {
            unsafe {
                self.ctx.OMSetRenderTargets(Some(&[Some(rt.clone())]), None);
                let clear = if self.transparent { [0.0, 0.0, 0.0, 0.0] } else { [0.1, 0.1, 0.12, 1.0] };
                self.ctx.ClearRenderTargetView(&rt, &clear);
            }
            let _ = self.renderer.borrow_mut().render(&self.ctx, &rt, egui_ctx, ro);
            drain_actions(&mut self.egui_winit, &mut self.actions, &self.device,
                &self.ctx, Some(&rt), viewport_id);
            unsafe { let _ = self.swap.Present(1, DXGI_PRESENT(0)); }
        }
        let _ = size;
    }
}

#[cfg(test)]
mod readback_tests {
    use super::*;

    #[test]
    fn screenshot_readback_flips_rows_and_swaps_bgra_to_rgba() {
        // 两行、每行 2 像素。D3D11 内自下而上存：第 0 行是屏幕底部。
        // 行距 12 字节（8 有效 + 4 padding），模拟 D3D11_MAPPED_SUBRESOURCE.RowPitch。
        let src = [
            // row 0（底行）：红(BGRA) / 绿(BGRA)，再 4 字节 padding
            0x00, 0x00, 0xff, 0xff, 0x00, 0xff, 0x00, 0x80, 0xee, 0xee, 0xee, 0xee,
            // row 1（顶行）：蓝(BGRA) / 白(BGRA)，再 4 字节 padding
            0xff, 0x00, 0x00, 0x40, 0xff, 0xff, 0xff, 0xff, 0xdd, 0xdd, 0xdd, 0xdd,
        ];
        let out = bgra_bottom_up_to_rgba_top_down(&src, 12, 2, 2);
        assert_eq!(out, vec![
            0x00, 0x00, 0xff, 0x40, 0xff, 0xff, 0xff, 0xff, // 顶行：蓝、白
            0xff, 0x00, 0x00, 0xff, 0x00, 0xff, 0x00, 0x80, // 底行：红、绿
        ]);
    }

    #[test]
    fn wgsl_frame_keeps_body_in_canvas_coords_when_capture_has_residual() {
        // 窗口被屏幕右缘夹边时抓屏残差可达数百像素；材质 p 是渲染目标（画布）坐标，
        // body 不能再叠加 residual，否则透镜整体右偏出岛（玻璃透镜移动后错位根因）。
        let mut u = GlassParams::default();
        u.bounds = [365.2, 640.5, 389.5, 52.5]; // 顶原点 body=[365.2, 10.5, 389.5, 52.5]
        u.extra = [26.25, 1680.0, 703.5, 0.0];
        u.params = [0.0, 1.75, 1.0, 0.0];
        u.quad = [0.0, 300.0, 0.0, 0.0]; // residual_x = 300
        u.notch = [0.0, 14.0, 0.0, 1.0];
        let frame = WgslFrame::from_glass(
            &u, [0.0; 32], 1680, 703, 1.0, (800.0, 0.0), 0.0, 0.0, 0.0, 0.5,
        );
        assert!((frame.body[0] - 365.2).abs() < 0.01, "body.x 不应叠加 residual：{:?}", frame.body);
        assert!((frame.body[1] - 10.5).abs() < 0.01, "body.y 应为顶原点：{:?}", frame.body);
        assert_eq!(f32::from_bits(frame.count[2]), 300.0, "residual.x 应存入 count.z");
        assert_eq!(f32::from_bits(frame.count[3]), 0.0, "residual.y 应存入 count.w");
        assert!((frame.capture[2] - 1680.0).abs() < 0.01);
        assert!((frame.capture[3] - 703.5).abs() < 0.01);
    }

    #[test]
    fn adapter_score_prefers_discrete_over_integrated() {
        let mut igpu = DXGI_ADAPTER_DESC1::default();
        igpu.VendorId = 0x8086;
        igpu.DedicatedVideoMemory = 128 * 1024 * 1024;
        let mut dgpu = DXGI_ADAPTER_DESC1::default();
        dgpu.VendorId = 0x10DE;
        dgpu.DedicatedVideoMemory = 4 * 1024 * 1024 * 1024;
        assert!(D3d11Runtime::adapter_score(&dgpu) > D3d11Runtime::adapter_score(&igpu));

        let mut intel_arc = DXGI_ADAPTER_DESC1::default();
        intel_arc.VendorId = 0x8086;
        intel_arc.DedicatedVideoMemory = 8 * 1024 * 1024 * 1024;
        assert!(D3d11Runtime::adapter_score(&intel_arc) > D3d11Runtime::adapter_score(&igpu));
    }
}

#[cfg(test)]
mod wgc_retry_tests {
    use super::{WgcRetry, WGC_RETRY_BASE_MS, WGC_RETRY_MAX_MS};
    use std::time::{Duration, Instant};

    #[test]
    fn backoff_doubles_until_capped() {
        let mut retry = WgcRetry::new();
        let t = Instant::now();
        // 失败不 latch：每次失败都能重新排期，等待时长 500/1000/2000/4000/8000 封顶。
        assert_eq!(retry.schedule(t), 500);
        assert_eq!(retry.schedule(t), 1000);
        assert_eq!(retry.schedule(t), 2000);
        assert_eq!(retry.schedule(t), 4000);
        for _ in 0..4 { assert_eq!(retry.schedule(t), WGC_RETRY_MAX_MS); }
        assert_eq!(WGC_RETRY_BASE_MS, 500);
    }

    #[test]
    fn retry_is_not_due_until_wait_elapses() {
        let mut retry = WgcRetry::new();
        let t = Instant::now();
        assert!(!retry.pending());
        assert!(!retry.due(t), "无待重试时刻不应到期");
        assert_eq!(retry.schedule(t), 500);
        assert!(retry.pending());
        assert!(!retry.due(t + Duration::from_millis(499)), "未到时间不重建");
        assert!(retry.due(t + Duration::from_millis(500)), "到点触发重建");
    }

    #[test]
    fn success_clears_pending_and_resets_backoff() {
        let mut retry = WgcRetry::new();
        let t = Instant::now();
        retry.schedule(t);          // 500
        retry.schedule(t);          // 1000
        assert!(retry.pending());
        retry.clear();
        assert!(!retry.pending(), "重建成功后不再挂着重试");
        assert!(!retry.due(t + Duration::from_secs(10)));
        assert_eq!(retry.schedule(t), WGC_RETRY_BASE_MS, "下次失败从 200ms 重新起");
    }

    #[test]
    fn pending_guard_prevents_rebuild_storm() {
        let mut retry = WgcRetry::new();
        let t = Instant::now();
        // size_mismatch 每帧都会来；只要已有待重试就不能重复排期，否则退避永远停在 500ms。
        let first = retry.schedule(t);
        assert!(!retry.due(t + Duration::from_millis(199)));
        if !retry.pending() { retry.schedule(t); }
        assert_eq!(retry.backoff_ms, first * 2, "重复排期不得再推进退避");
    }
}

#[cfg(all(test, feature="sdk-js"))]
mod probe_tests {
    use super::*;

    #[test]
    fn probe_coverage_counts_inner_body_pixels() {
        // 64x32 RT（整画布 640x320 降采样），body 居中 320x160；内缩 20% 后有效区域 192x96。
        let (w, h) = (64u32, 32u32);
        let body = [160.0, 80.0, 320.0, 160.0];
        let mut alphas = vec![0u8; (w * h) as usize];
        // 只在 body 内部靠边一圈涂不透明：外圈描边型材质的典型形态。
        for y in 0..h {
            for x in 0..w {
                let fx = (x as f32 + 0.5) / w as f32 * 640.0;
                let fy = (y as f32 + 0.5) / h as f32 * 320.0;
                let inside_body = fx >= 160.0 && fx < 480.0 && fy >= 80.0 && fy < 240.0;
                let inset = fx >= 192.0 && fx < 448.0 && fy >= 112.0 && fy < 208.0;
                if inside_body && !inset { alphas[(y * w + x) as usize] = 255; }
            }
        }
        let cov = probe_coverage(&alphas, w, h, body, (640.0, 320.0));
        assert_eq!(cov, 0.0, "只有外圈描边时内部覆盖率应为 0：{cov}");
        for a in alphas.iter_mut() { *a = 255; }
        let cov_full = probe_coverage(&alphas, w, h, body, (640.0, 320.0));
        assert!((cov_full - 1.0).abs() < 1e-6, "整体不透明覆盖率应为 1：{cov_full}");
        // body 外的不透明像素不计入（半侧透明）。
        for y in 0..h {
            for x in 0..w {
                let fx = (x as f32 + 0.5) / w as f32 * 640.0;
                alphas[(y * w + x) as usize] = if fx >= 320.0 { 255 } else { 0 };
            }
        }
        let cov_half = probe_coverage(&alphas, w, h, body, (640.0, 320.0));
        assert!((cov_half - 0.5).abs() < 0.12, "右半不透明覆盖率应约 0.5：{cov_half}");
    }

    #[test]
    fn classify_material_coverage_splits_three_kinds() {
        assert_eq!(classify_material_coverage(0.8, 0.0), (true, false));   // 整套外观
        assert_eq!(classify_material_coverage(0.0, 0.9), (false, true));   // 透明标
        assert_eq!(classify_material_coverage(0.1, 0.2), (false, false));  // 外圈描边
        assert_eq!(classify_material_coverage(0.6, 0.9), (true, false));   // 展开态已盖住不看收起态
    }
}
