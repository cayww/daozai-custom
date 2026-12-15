//! D3D11 原生材质包（方案 B）。
//!
//! 材质插件只提供一个 `float4 material(MaterialIn i)` 函数；宿主用下面的 HLSL
//! prelude 包住它，编译成 `ps_5_0` DXBC，然后直接用岛仔现有的 D3D11 全屏三角形
//! pass 绘制。`sdk-material`（wgpu/WGSL）那套代码不参与。

use base64::Engine as _;
use std::sync::Mutex;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn fail(text: &str) -> Box<dyn std::error::Error> {
    text.to_owned().into()
}

/// 宿主提供给材质入口的 HLSL 前缀。插件不要重复声明 `U`/`P` cbuffer、`bg`/`samp`、
/// `vs`/`fs` 或 `MaterialIn`，只实现 `material()`。
///
/// `b0` 与内置玻璃的 `GlassParams` 完全一致；`b1` 是插件设置值，8 个 float4
/// 对应清单里最多 32 个 number 设置项。
pub const MATERIAL_PRELUDE: &str = r#"
#define DZ_MAX_CTL 13

cbuffer U : register(b0) {
    float4 bounds;
    float4 params;
    float4 extra;
    float4 tint;
    float4 quad;
    float4 misc;
    float4 crect[DZ_MAX_CTL];
    float4 cprm[DZ_MAX_CTL];
    float4 cstyle[DZ_MAX_CTL];
    float4 look;
    float4 notch;
    float4 lightcfg;
    float4 meta;
    float4 meta2;
};
cbuffer P : register(b1) {
    float4 plugin_params[8];
};

Texture2D<float4> bg : register(t0);
SamplerState samp : register(s0);

struct VSOut {
    float4 pos : SV_POSITION;
    float2 uv  : TEXCOORD0;
};

VSOut dz_vs(uint id : SV_VertexID) {
    float2 xy[3] = { float2(-1,-1), float2(3,-1), float2(-1,3) };
    float2 uv[3] = { float2(0,0),  float2(2,0),  float2(0,2)  };
    VSOut o;
    o.pos = float4(xy[id], 0.0, 1.0);
    o.uv  = uv[id];
    return o;
}

struct MaterialIn {
    float2 uv;        // 画布归一化坐标（0..1）
    float2 pixel;     // 窗口内物理像素，y 从底向上（与 bounds 同基准）
    float4 bounds;    // 岛体矩形 xy=左下，zw=宽高
    float radius;     // 岛体圆角半径（物理像素）
    float4 values[8]; // 插件设置值，按清单 settings 顺序排列
};

// 采样岛体背后的桌面。px 是窗口内、底原点的物理像素。
float3 dz_backdrop(float2 px) {
    uint w, h;
    bg.GetDimensions(w, h);
    float2 screen_px = float2(px.x + quad.y, (extra.z - px.y) + quad.z);
    float2 uv = saturate(screen_px / float2(max(w, 1u), max(h, 1u)));
    if (quad.x > 0.5) uv.y = 1.0 - uv.y;
    return bg.SampleLevel(samp, uv, 0.0).rgb;
}

float dz_rr_sdf(float2 p, float2 b, float r) {
    float2 q = abs(p) - b + r;
    return min(max(q.x, q.y), 0.0) + length(max(q, float2(0,0))) - r;
}

// 岛体形状遮罩：<0 在岛内。第一版只按圆角矩形，刘海/左右停靠形状沿用内置玻璃。
float dz_island_sdf(float2 local) {
    float2 half_size = max(bounds.zw * 0.5 - 3.0, float2(2,2));
    float r = max(min(extra.x - 3.0, min(half_size.x, half_size.y)), 0.0);
    return dz_rr_sdf(local, half_size, r);
}
"#;

/// 必须放在插件源码之后：HLSL 不允许在定义前调用函数。
const MATERIAL_EPILOGUE: &str = r#"
float4 dz_fs(VSOut i) : SV_TARGET {
    float2 px = i.uv * extra.xy;
    float2 local = px - bounds.xy - bounds.zw * 0.5;
    MaterialIn m;
    m.uv = i.uv;
    m.pixel = px;
    m.bounds = bounds;
    m.radius = extra.x;
    [unroll]
    for (int k = 0; k < 8; k++) { m.values[k] = plugin_params[k]; }
    float4 c = material(m);
    float aa = 1.0 - smoothstep(-1.0, 1.0, dz_island_sdf(local));
    float cov = saturate(c.a * aa);
    // DComp 交换链需要预乘 alpha。
    return float4(c.rgb * cov, cov);
}
"#;

#[derive(Default)]
struct ActiveMaterial {
    generation: u64,
    /// 参数变化时递增：让 runtime 重新探测材质类型（如参数切换是否覆盖岛体），
    /// 但不重建着色器。
    probe_epoch: u64,
    key: String,
    id: Option<String>,
    dxbc: Option<Vec<u8>>,
    /// WGSL 转译材质配套的顶点着色器 DXBC（`daozai_vs`）；HLSL/DXBC 材质为 None。
    vs_dxbc: Option<Vec<u8>>,
    params: [f32; 32],
    /// 当前材质是否由 WGSL 转译而来（决定 runtime 用 Frame 布局而非 GlassParams 布局）。
    is_wgsl: bool,
    /// 清单 `material.layer` 声明覆盖方式：0=未声明（runtime 探测），1=body，2=overlay，3=collapsed。
    layer: u8,
    /// 编译失败的报错，同源码不重复编译、直接复用该错误。
    error: Option<String>,
}

fn active() -> &'static Mutex<ActiveMaterial> {
    static ACTIVE: Mutex<ActiveMaterial> = Mutex::new(ActiveMaterial {
        generation: 0,
        probe_epoch: 0,
        key: String::new(),
        id: None,
        dxbc: None,
        vs_dxbc: None,
        params: [0.0; 32],
        is_wgsl: false,
        layer: 0,
        error: None,
    });
    &ACTIVE
}

fn lock() -> std::sync::MutexGuard<'static, ActiveMaterial> {
    active().lock().unwrap_or_else(|e| e.into_inner())
}

/// runtime 侧创建 PS/VS 失败（或材质不是 WGSL 转译、根本画不出来）时标记不可用，
/// 让宿主退回基础皮肤而不是落回内置液态玻璃 pass。
static UNUSABLE_GEN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

pub fn mark_unusable(generation: u64) {
    UNUSABLE_GEN.store(generation, std::sync::atomic::Ordering::Relaxed);
}

/// 当前激活材质是否可以真正参与渲染（编译成功且是 WGSL 转译、runtime 未报不可用）。
/// 宿主的 effective_skin / needs_glass_pass 据此在材质失败时回退基础皮肤。
pub fn usable() -> bool {
    let state = lock();
    state.dxbc.is_some()
        && state.is_wgsl
        && UNUSABLE_GEN.load(std::sync::atomic::Ordering::Relaxed) != state.generation
}

/// 材质参数版本：参数变化时递增，runtime 据此重新探测材质类型。
pub fn probe_epoch() -> u64 {
    lock().probe_epoch
}

/// 清单 `material.layer` 声明码（1=body，2=overlay，3=collapsed）；未声明返回 None，
/// 由 runtime 用展开/收起态离屏覆盖率探测判断。
pub fn layer_hint() -> Option<u8> {
    let layer = lock().layer;
    (layer != 0).then_some(layer)
}

/// App 每帧同步当前激活的材质。只有源码/入口变化时才重新编译，参数变化只更新 uniform。
pub fn set_active(id: Option<&str>, entry: &str, source: &str, params: [f32; 32], layer: u8) -> Result<()> {
    if id.is_none() || source.is_empty() {
        clear();
        return Ok(());
    }
    let id = id.unwrap_or_default();
    let key = format!("{id}\0{entry}\0{source}");
    {
        let mut state = lock();
        if state.key == key {
            // 同源码：不再重复编译（失败时也不重试，复用上次错误）。
            if state.params != params || state.layer != layer {
                state.params = params;
                state.layer = layer;
                state.probe_epoch += 1;
            }
            return Ok(());
        }
    }
    let compiled = compile_package_shaders(entry, source);
    #[cfg(windows)]
    crate::wgc::log(&format!(
        "[wgsl-mat] set_active id={id} entry={entry} is_wgsl={} result={}",
        entry.ends_with(".wgsl"),
        match &compiled {
            Ok((ps, vs)) => format!("OK ps={} bytes vs={}", ps.len(),
                vs.as_ref().map_or("builtin".to_owned(), |b| format!("{} bytes", b.len()))),
            Err(e) => format!("ERR {e}"),
        }
    ));
    let mut state = lock();
    state.generation += 1;
    state.probe_epoch += 1;
    UNUSABLE_GEN.store(0, std::sync::atomic::Ordering::Relaxed);
    state.key = key;
    state.id = Some(id.to_owned());
    state.params = params;
    state.is_wgsl = entry.ends_with(".wgsl");
    state.layer = layer;
    match compiled {
        Ok((dxbc, vs_dxbc)) => {
            state.dxbc = Some(dxbc);
            state.vs_dxbc = vs_dxbc;
            state.error = None;
            Ok(())
        }
        Err(error) => {
            // 记录失败，避免每帧重复编译/刷日志；源码变了自然会重新编译。
            state.dxbc = None;
            state.vs_dxbc = None;
            state.error = Some(error.clone());
            Err(fail(&error))
        }
    }
}

/// 叠加型材质（只画外圈）场景的「玻璃透镜底座」材质。
///
/// 玻璃透镜（Skin::GlassLens）原本由内置 glass_lens.wgsl 材质渲染；一旦启用只画外圈的
/// 叠加型材质（多彩描边等），材质 pass 被插件占用，底座就不能再靠 HLSL 玻璃 pass 顶替
/// （那样外观会从暗色棚灯变成液态玻璃）。这里单独存一份底座材质：runtime 先画它，再叠插件材质。
struct BaseMaterial {
    generation: u64,
    key: String,
    dxbc: Option<Vec<u8>>,
    vs_dxbc: Option<Vec<u8>>,
    params: [f32; 32],
    is_wgsl: bool,
}

fn base() -> &'static Mutex<BaseMaterial> {
    static BASE: Mutex<BaseMaterial> = Mutex::new(BaseMaterial {
        generation: 0,
        key: String::new(),
        dxbc: None,
        vs_dxbc: None,
        params: [0.0; 32],
        is_wgsl: false,
    });
    &BASE
}

fn base_lock() -> std::sync::MutexGuard<'static, BaseMaterial> {
    base().lock().unwrap_or_else(|e| e.into_inner())
}

/// 设置玻璃透镜底座材质（内置 glass_lens.wgsl）。源码不变时只更新参数。
pub fn set_base_lens(entry: &str, source: &str, params: [f32; 32]) -> Result<()> {
    if source.is_empty() { clear_base_lens(); return Ok(()); }
    let key = format!("{entry}\0{source}");
    {
        let state = base_lock();
        if state.key == key && state.dxbc.is_some() {
            // 先释放 std::sync::Mutex 守卫再重新加锁：守卫被遮蔽不会提前 drop，
            // 直接再次 base_lock() 会自死锁（整帧卡死无响应）。与 set_active 一致。
            drop(state);
            let mut state = base_lock();
            state.params = params;
            return Ok(());
        }
    }
    let compiled = compile_package_shaders(entry, source);
    let mut state = base_lock();
    state.generation += 1;
    state.key = key;
    state.params = params;
    state.is_wgsl = entry.ends_with(".wgsl");
    match compiled {
        Ok((dxbc, vs_dxbc)) => { state.dxbc = Some(dxbc); state.vs_dxbc = vs_dxbc; Ok(()) }
        Err(error) => { state.dxbc = None; state.vs_dxbc = None; Err(fail(&error)) }
    }
}

/// 清掉玻璃透镜底座材质（离开叠加材质/玻璃透镜皮肤时调用）。
pub fn clear_base_lens() {
    let mut state = base_lock();
    if state.dxbc.is_none() && state.key.is_empty() { return; }
    state.generation += 1;
    state.key.clear();
    state.dxbc = None;
    state.vs_dxbc = None;
    state.params = [0.0; 32];
    state.is_wgsl = false;
}

/// 取底座透镜材质：`(generation, ps_dxbc, vs_dxbc, params, is_wgsl)`。
pub fn base_snapshot() -> Option<(u64, Vec<u8>, Option<Vec<u8>>, [f32; 32], bool)> {
    let state = base_lock();
    let dxbc = state.dxbc.clone()?;
    Some((state.generation, dxbc, state.vs_dxbc.clone(), state.params, state.is_wgsl))
}

/// 底座透镜材质参数（变化不递增 generation）。
pub fn base_params() -> [f32; 32] {
    base_lock().params
}

/// 没有激活材质时清掉像素着色器，D3D11 运行时回退到内置液态玻璃 pass。
pub fn clear() {
    let mut state = lock();
    if state.dxbc.is_none() && state.id.is_none() {
        return;
    }
    state.generation += 1;
    state.key.clear();
    state.id = None;
    state.dxbc = None;
    state.vs_dxbc = None;
    state.params = [0.0; 32];
    state.is_wgsl = false;
    state.layer = 0;
    state.error = None;
}

/// 渲染线程取当前 DXBC。generation 变化代表需要重建 VS/PS。
/// 返回 `(generation, ps_dxbc, vs_dxbc, params, is_wgsl)`。
pub fn snapshot() -> Option<(u64, Vec<u8>, Option<Vec<u8>>, [f32; 32], bool)> {
    let state = lock();
    let dxbc = state.dxbc.clone()?;
    Some((state.generation, dxbc, state.vs_dxbc.clone(), state.params, state.is_wgsl))
}

/// 插件设置值（即使没有材质也返回全 0，便于每帧更新 b1）。
pub fn active_params() -> [f32; 32] {
    lock().params
}

/// 安装/加载材质包时调用。`.hlsl` 现场编译，`.dxbc` 是 base64 文本形式的预编译 blob。
pub fn validate_plugin_shader(entry: &str, source: &str) -> std::result::Result<(), String> {
    compile_package_source(entry, source).map(|_| ())
}

/// 返回可以直接喂给 `ID3D11Device::CreatePixelShader` 的 DXBC。
pub fn compile_package_source(entry: &str, source: &str) -> std::result::Result<Vec<u8>, String> {
    compile_package_shaders(entry, source).map(|(ps, _)| ps)
}

/// 返回 `(像素着色器 DXBC, 可选顶点着色器 DXBC)`。
/// WGSL 材质额外产出 `daozai_vs`（与 WGSL 同坐标系），HLSL/DXBC 材质复用内置玻璃 VS。
pub fn compile_package_shaders(
    entry: &str,
    source: &str,
) -> std::result::Result<(Vec<u8>, Option<Vec<u8>>), String> {
    if entry.ends_with(".dxbc") {
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(source.trim())
            .map_err(|e| format!("材质 DXBC 不是有效的 base64：{e}"))?;
        if bytes.len() < 4 || &bytes[..4] != b"DXBC" {
            return Err("材质 DXBC 缺少 DXBC 文件头".to_owned());
        }
        return Ok((bytes, None));
    }
    if entry.ends_with(".hlsl") {
        let mut hlsl = String::with_capacity(
            MATERIAL_PRELUDE.len() + source.len() + MATERIAL_EPILOGUE.len() + 2,
        );
        hlsl.push_str(MATERIAL_PRELUDE);
        hlsl.push('\n');
        hlsl.push_str(source);
        hlsl.push_str(MATERIAL_EPILOGUE);
        return compile_hlsl(&hlsl).map(|ps| (ps, None));
    }
    if entry.ends_with(".wgsl") {
        #[cfg(all(windows, feature = "wgsl-translate"))]
        {
            // 市场材质包是 WGSL：用 naga 转译成 HLSL 再编 vs_5_0/ps_5_0 DXBC，
            // 走 D3D11 栈。所有插件共用上游 prelude，宿主函数映射只在转译层做一次，
            // 市场新增/更新材质包无需逐款改代码。
            let shaders = crate::shell::wgsl_translate::translated_shaders(source)?;
            return Ok((shaders.ps, Some(shaders.vs)));
        }
        #[cfg(not(all(windows, feature = "wgsl-translate")))]
        return Err("该构建未启用 WGSL 材质转译".to_owned());
    }
    Err("材质包入口必须是 .hlsl 或 .dxbc（base64 文本）".to_owned())
}

#[cfg(windows)]
fn compile_hlsl(hlsl: &str) -> std::result::Result<Vec<u8>, String> {
    use windows::core::s;
    use windows::Win32::Graphics::Direct3D::{Fxc::D3DCompile, ID3DBlob};

    let mut code: Option<ID3DBlob> = None;
    let mut errors: Option<ID3DBlob> = None;
    let result = unsafe {
        D3DCompile(
            hlsl.as_ptr().cast(),
            hlsl.len(),
            None,
            None,
            None,
            s!("dz_fs"),
            s!("ps_5_0"),
            0,
            0,
            &mut code,
            Some(&mut errors),
        )
    };
    if let Err(error) = result {
        let detail = errors
            .as_ref()
            .map(|blob| unsafe {
                std::slice::from_raw_parts(
                    blob.GetBufferPointer().cast::<u8>(),
                    blob.GetBufferSize(),
                )
            })
            .map(|bytes| String::from_utf8_lossy(bytes).trim_matches('\0').trim().to_owned())
            .unwrap_or_default();
        return Err(format!("HLSL 材质编译失败：{error} {detail}"));
    }
    let blob = code.ok_or_else(|| "HLSL 材质编译未返回 DXBC".to_owned())?;
    let bytes = unsafe {
        std::slice::from_raw_parts(
            blob.GetBufferPointer().cast::<u8>(),
            blob.GetBufferSize(),
        )
    };
    Ok(bytes.to_vec())
}

#[cfg(not(windows))]
fn compile_hlsl(_hlsl: &str) -> std::result::Result<Vec<u8>, String> {
    Err("D3D11 材质包只在 Windows 上受支持".to_owned())
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"
float4 material(MaterialIn i) {
    float3 bg = dz_backdrop(i.pixel);
    float3 tint = float3(0.05, 0.35, 0.75) * saturate(i.values[0].x);
    return float4(lerp(bg, tint, 0.4), 1.0);
}
"#;

    #[test]
    fn hlsl_material_compiles_to_dxbc() {
        let dxbc = compile_package_source("material.hlsl", SAMPLE).expect("示例 HLSL 应能编译");
        assert_eq!(&dxbc[..4], b"DXBC");
    }

    #[test]
    fn wgsl_entry_reports_translation_error_for_invalid_source() {
        // WGSL 现在走通用转译层：无效 WGSL 应报解析/校验错误，而不是"请改用 HLSL/DXBC"。
        let err = compile_package_source("material.wgsl", "fn material() {}").unwrap_err();
        assert!(!err.contains("请让插件作者改用"), "{err}");
    }

    #[test]
    #[cfg(all(windows, feature = "wgsl-translate"))]
    fn wgsl_entry_translates_real_material_to_dxbc() {
        // 真实 WGSL 材质体 + 上游 prelude 应能转译成可编译的 DXBC。
        let body = r#"
fn material(i : MaterialIn) -> vec4<f32> {
    return vec4<f32>(sample_backdrop(i.px), 1.0);
}
"#;
        let dxbc = compile_package_source("material.wgsl", body)
            .expect("合法 WGSL 材质应能转译成 DXBC");
        assert_eq!(&dxbc[..4], b"DXBC");
    }

    /// 市场真实 WGSL 材质（液态流动）必须能转译成 DXBC。
    /// 回归：D3DCompile 入口名曾因 &str 无 NUL 被读成 "daozai_fsCNY" 导致安装失败。
    #[test]
    #[cfg(all(windows, feature = "wgsl-translate"))]
    fn real_market_wgsl_material_translates_to_dxbc() {
        let source = include_str!("fixtures/liquid-flow-material.wgsl");
        let dxbc = compile_package_source("material.wgsl", source)
            .expect("市场真实 WGSL 材质应能转译成 DXBC");
        assert_eq!(&dxbc[..4], b"DXBC");
        assert!(dxbc.len() > 1000, "DXBC 不应为空");
    }

    #[test]
    #[cfg(all(windows, feature = "wgsl-translate"))]
    fn real_market_prism_wave_translates_to_dxbc() {
        let source = include_str!("fixtures/prism-wave-material.wgsl");
        match compile_package_source("material.wgsl", source) {
            Ok(dxbc) => { eprintln!("PRISM OK {} bytes", dxbc.len()); assert_eq!(&dxbc[..4], b"DXBC"); }
            Err(e) => panic!("PRISM FAIL: {e}"),
        }
    }


    /// 真实 D3D11 离屏渲染：验证转译材质的顶点坐标系/背景采样方向与 Frame 语义。
    #[test]
    #[cfg(all(windows, feature = "wgsl-translate"))]
    fn prism_wave_offscreen_render_orientation() {
        use windows::Win32::Foundation::BOOL;
        use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP, D3D_FEATURE_LEVEL_11_0, D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST};
        use windows::Win32::Graphics::Direct3D11::*;
        use windows::Win32::Graphics::Dxgi::Common::*;
        use windows::Win32::Foundation::HMODULE;
        use windows::Win32::Foundation::RECT;
        use std::ptr;
        const W: u32 = 400;
        const H: u32 = 200;
        #[repr(C)]
        #[derive(Clone, Copy)]
        struct Frame {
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
    let source = include_str!("fixtures/prism-wave-material.wgsl");
    let (ps_bytes, vs_bytes) = compile_package_shaders("material.wgsl", source).expect("translate");
    let vs_bytes = vs_bytes.expect("wgsl vs");

    let mut device: Option<ID3D11Device> = None;
    let mut ctx: Option<ID3D11DeviceContext> = None;
    unsafe {
        D3D11CreateDevice(
            None,
            D3D_DRIVER_TYPE_HARDWARE,
            HMODULE(ptr::null_mut()),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            Some(&[D3D_FEATURE_LEVEL_11_0]),
            D3D11_SDK_VERSION,
            Some(&mut device),
            None,
            Some(&mut ctx),
        )
        .or_else(|_| {
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_WARP,
                HMODULE(ptr::null_mut()),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                Some(&[D3D_FEATURE_LEVEL_11_0]),
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut ctx),
            )
        })
        .expect("D3D11 device");
    }
    let device = device.unwrap();
    let ctx = ctx.unwrap();

    unsafe {
        let mut vs = None;
        device.CreateVertexShader(&vs_bytes, None, Some(&mut vs)).expect("vs");
        let mut ps = None;
        device.CreatePixelShader(&ps_bytes, None, Some(&mut ps)).expect("ps");

        // 背景：上半绿、下半红（BGRA 字节）。顶行=y0。
        let mut bg = vec![0u8; (W * H * 4) as usize];
        for y in 0..H {
            for x in 0..W {
                let i = ((y * W + x) * 4) as usize;
                if y < H / 2 {
                    bg[i..i + 4].copy_from_slice(&[0, 255, 0, 255]); // 绿
                } else {
                    bg[i..i + 4].copy_from_slice(&[0, 0, 255, 255]); // 红
                }
            }
        }
        let bg_desc = D3D11_TEXTURE2D_DESC {
            Width: W,
            Height: H,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: D3D11_USAGE_IMMUTABLE,
            BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
            CPUAccessFlags: 0,
            MiscFlags: 0,
        };
        let init = D3D11_SUBRESOURCE_DATA { pSysMem: bg.as_ptr().cast(), SysMemPitch: W * 4, SysMemSlicePitch: 0 };
        let mut bg_tex = None;
        device.CreateTexture2D(&bg_desc, Some(&init), Some(&mut bg_tex)).expect("bg tex");
        let mut bg_srv = None;
        device.CreateShaderResourceView(&bg_tex.unwrap(), None, Some(&mut bg_srv)).expect("bg srv");

        // 渲染目标
        let rt_desc = D3D11_TEXTURE2D_DESC {
            Width: W,
            Height: H,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_R8G8B8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: D3D11_BIND_RENDER_TARGET.0 as u32,
            CPUAccessFlags: 0,
            MiscFlags: 0,
        };
        let mut rt_tex = None;
        device.CreateTexture2D(&rt_desc, None, Some(&mut rt_tex)).expect("rt tex");
        let rt_tex = rt_tex.unwrap();
        let mut rtv = None;
        device.CreateRenderTargetView(&rt_tex, None, Some(&mut rtv)).expect("rtv");
        let rtv = rtv.unwrap();

        // Frame：顶原点坐标，岛体居中 [100,50,200,100]
        let mut frame = Frame {
            capture: [0.0, 0.0, W as f32, H as f32],
            body: [100.0, 50.0, 200.0, 100.0],
            shape: [20.0, 1.0, -1.0, -1.0],
            notch: [0.0; 4],
            env: [0.5, 0.5, 1.0, 1.0],
            tint: [1.0, 1.0, 1.0, 1.0],
            tex: [W as f32, H as f32, W as f32, H as f32],
            count: [0; 4],
            ctl_rect: [[0.0; 4]; 16],
            ctl_shape: [[0.0; 4]; 16],
            ctl_spring: [[0.0; 4]; 16],
            params: [[0.0; 4]; 8],
            motion: [0.0, 0.5, 0.0, 0.0],
        };
        let p = [0.80, 56.0, 0.65, 10.0, 0.85, 0.90, 1.20, 0.90, 1.1, 1.0, 0.86, 1.20];
        for (i, v) in p.iter().enumerate() {
            frame.params[i / 4][i % 4] = *v;
        }
        let cb_desc = D3D11_BUFFER_DESC {
            ByteWidth: std::mem::size_of::<Frame>() as u32,
            Usage: D3D11_USAGE_IMMUTABLE,
            BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32,
            CPUAccessFlags: 0,
            MiscFlags: 0,
            StructureByteStride: 0,
        };
        let cb_init = D3D11_SUBRESOURCE_DATA { pSysMem: (&frame as *const Frame).cast(), SysMemPitch: 0, SysMemSlicePitch: 0 };
        let mut cb = None;
        device.CreateBuffer(&cb_desc, Some(&cb_init), Some(&mut cb)).expect("cb");
        let cb = cb.unwrap();

        let mut sampler = None;
        device.CreateSamplerState(
            &D3D11_SAMPLER_DESC {
                Filter: D3D11_FILTER_MIN_MAG_MIP_LINEAR,
                AddressU: D3D11_TEXTURE_ADDRESS_CLAMP,
                AddressV: D3D11_TEXTURE_ADDRESS_CLAMP,
                AddressW: D3D11_TEXTURE_ADDRESS_CLAMP,
                ComparisonFunc: D3D11_COMPARISON_ALWAYS,
                BorderColor: [0.0; 4],
                MaxAnisotropy: 1,
                MinLOD: 0.0,
                MaxLOD: f32::MAX,
                MipLODBias: 0.0,
            },
            Some(&mut sampler),
        ).expect("sampler");
        let sampler = sampler.unwrap();

        let mut blend = None;
        device.CreateBlendState(
            &D3D11_BLEND_DESC {
                AlphaToCoverageEnable: BOOL(0),
                IndependentBlendEnable: BOOL(0),
                RenderTarget: [D3D11_RENDER_TARGET_BLEND_DESC {
                    BlendEnable: BOOL(1),
                    SrcBlend: D3D11_BLEND_ONE,
                    DestBlend: D3D11_BLEND_INV_SRC_ALPHA,
                    BlendOp: D3D11_BLEND_OP_ADD,
                    SrcBlendAlpha: D3D11_BLEND_ONE,
                    DestBlendAlpha: D3D11_BLEND_INV_SRC_ALPHA,
                    BlendOpAlpha: D3D11_BLEND_OP_ADD,
                    RenderTargetWriteMask: D3D11_COLOR_WRITE_ENABLE_ALL.0 as u8,
                }; 8],
            },
            Some(&mut blend),
        ).expect("blend");
        let blend = blend.unwrap();

        let clear = [0.0f32; 4];
        ctx.ClearRenderTargetView(&rtv, &clear);
        ctx.OMSetRenderTargets(Some(&[Some(rtv.clone())]), None);
        ctx.RSSetViewports(Some(&[D3D11_VIEWPORT {
            TopLeftX: 0.0, TopLeftY: 0.0, Width: W as f32, Height: H as f32,
            MinDepth: 0.0, MaxDepth: 1.0,
        }]));
        ctx.RSSetScissorRects(Some(&[RECT { left: 0, top: 0, right: W as i32, bottom: H as i32 }]));
        ctx.IASetPrimitiveTopology(D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
        ctx.VSSetShader(&vs.unwrap(), None);
        ctx.PSSetShader(&ps.unwrap(), None);
        ctx.PSSetConstantBuffers(0, Some(&[Some(cb)]));
        ctx.PSSetShaderResources(1, Some(&[Some(bg_srv.unwrap())]));
        ctx.PSSetSamplers(0, Some(&[None, None, Some(sampler)]));
        ctx.OMSetBlendState(&blend, Some(&[0.0; 4]), u32::MAX);
        ctx.Draw(3, 0);

        // 读回
        let stage_desc = D3D11_TEXTURE2D_DESC {
            Width: W, Height: H, MipLevels: 1, ArraySize: 1,
            Format: DXGI_FORMAT_R8G8B8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: D3D11_USAGE_STAGING, BindFlags: 0,
            CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32, MiscFlags: 0,
        };
        let mut stage = None;
        device.CreateTexture2D(&stage_desc, None, Some(&mut stage)).expect("stage");
        let stage = stage.unwrap();
        ctx.CopyResource(&stage, &rt_tex);
        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        ctx.Map(&stage, 0, D3D11_MAP_READ, 0, Some(&mut mapped)).expect("map");
        let pitch = mapped.RowPitch as usize;
        let data = std::slice::from_raw_parts(mapped.pData.cast::<u8>(), pitch * H as usize);
        let px = |x: u32, y: u32| -> [u8; 4] {
            let i = y as usize * pitch + x as usize * 4;
            [data[i], data[i + 1], data[i + 2], data[i + 3]]
        };
        // 顶原点坐标验证：岛体上方透明；岛体上部为黑曜石深色；下部是透出背景的玻璃
        // （背景下半为红色，若 Y 轴/背景采样被翻转，上下两块会互换）。
        let above = px(200, 20);
        let top = px(200, 60);
        let bottom = px(200, 140);
        let below = px(200, 180);
        ctx.Unmap(&stage, 0);
        assert_eq!(above[3], 0, "岛体外应透明：{above:?}");
        assert_eq!(below[3], 0, "岛体外应透明：{below:?}");
        assert_eq!(top[3], 255, "岛体内应不透明：{top:?}");
        assert!(top[0] < 40 && top[1] < 40 && top[2] < 40, "上部应为黑曜石深色：{top:?}");
        assert!(bottom[0] > 80 && bottom[1] < 60, "下部应透出红色背景（方向正确）：{bottom:?}");
    }

    }

    /// 回归：set_base_lens 重复调用（同源码只更新参数）必须先释放 Mutex 守卫再重新加锁。
    /// 曾经因漏 drop 自死锁：玻璃透镜 + 多彩描边第二帧直接整帧卡死无响应。
    #[test]
    #[cfg(all(windows, feature = "wgsl-translate"))]
    fn set_base_lens_repeated_calls_do_not_deadlock() {
        let source = include_str!("../src/render/material_wgsl/glass_lens.wgsl");
        let mut p0 = [0.0_f32; 32];
        p0[0] = 1.0;
        assert!(set_base_lens("material.wgsl", source, p0).is_ok());
        let mut p1 = [0.0_f32; 32];
        p1[0] = 0.0;
        assert!(set_base_lens("material.wgsl", source, p1).is_ok(), "重复设置同源码不应死锁");
        assert_eq!(base_params(), p1, "同源码重复设置应更新参数");
        assert!(base_snapshot().is_some());
        clear_base_lens();
        assert!(base_snapshot().is_none(), "清掉后底座透镜材质应消失");
    }

    #[test]
    fn dxbc_entry_requires_base64_blob_header() {
        let blob = b"DXBC\x01\x02\x03\x04".to_vec();
        let encoded = base64::engine::general_purpose::STANDARD.encode(&blob);
        assert_eq!(compile_package_source("material.dxbc", &encoded).unwrap(), blob);
        let bad = base64::engine::general_purpose::STANDARD.encode(b"NOPE");
        assert!(compile_package_source("material.dxbc", &bad).is_err());
    }
}
