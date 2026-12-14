//! WGSL→HLSL→DXBC 通用转译：让市场 D3D12(WGSL) 材质包在 D3D11 栈编译。
//!
//! 流程：拼「上游 WGSL prelude + 插件 material.wgsl」→ naga parse/validate →
//! naga hlsl-out → d3dcompiler_47 编译 vs_5_0 + ps_5_0 → DXBC。
//!
//! 转译产物沿用上游 prelude 的绑定：`frame`=b0（Frame 布局）、
//! `backdrop`=t1、`backdrop_sampler`=s2；入口 `daozai_fs` / `daozai_vs`。
//! 由 D3D11 runtime 的 WGSL 材质路径按此布局填 b0 并绑定 t1/s2。
//!
//! **顶点着色器必须用转译出来的 `daozai_vs`，不能复用内置玻璃的 `glass.hlsl::vs`**：
//! WGSL 的 `daozai_vs` 把 uv(0,0) 放在 NDC(-1,+1)（顶左，y 向下），
//! 而内置 glass.vs 把 uv(0,0) 放在 NDC(-1,-1)（底左，y 向上）。混用会让材质的
//! 像素坐标、`frame.body`、背景采样全部上下颠倒（材质里的上下渐变/光带/涟漪方向全反）。

use std::sync::Mutex;

/// 上游 WGSL 材质宿主 prelude（与 src/d3d12/material/prelude.wgsl 一致）。
/// naga 的 HLSL writer 不支持 `override`，这里把那一行改成 `const`。
const WGSL_PRELUDE: &str = include_str!("../d3d12/material/prelude.wgsl");

/// 一对转译后的 DXBC：顶点（`daozai_vs`）与像素（`daozai_fs`）。
#[derive(Clone)]
pub(crate) struct TranslatedShaders {
    pub vs: Vec<u8>,
    pub ps: Vec<u8>,
}

/// 转译入口：给插件 WGSL body，返回 vs_5_0 / ps_5_0 DXBC 字节。
#[cfg(windows)]
fn generate_hlsl(plugin_source: &str) -> std::result::Result<String, String> {
    use naga::back::hlsl;

    let prelude = WGSL_PRELUDE.replace(
        "override daozai_srgb_target : bool = false;",
        "const daozai_srgb_target : bool = false;",
    );
    let combined = format!("{prelude}\n{plugin_source}\n");

    // 1. parse
    let module = naga::front::wgsl::parse_str(&combined)
        .map_err(|e| format!("WGSL 解析失败：{}", e.emit_to_string(&combined)))?;

    // 2. validate
    let info = naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::all(),
    )
    .validate(&module)
    .map_err(|e| format!("WGSL 校验失败：{}", e.emit_to_string(&combined)))?;

    // 3. WGSL → HLSL
    let options = hlsl::Options::default();
    let mut hlsl_source = String::new();
    {
        let mut writer = hlsl::Writer::new(&mut hlsl_source, &options);
        writer
            .write(&module, &info, None)
            .map_err(|e| format!("WGSL 转 HLSL 失败：{e:?}"))?;
    }
    Ok(hlsl_source)
}

#[cfg(windows)]
pub(crate) fn translate_wgsl_to_shaders(
    plugin_source: &str,
) -> std::result::Result<TranslatedShaders, String> {
    let hlsl_source = generate_hlsl(plugin_source)?;
    // 4. HLSL → DXBC（vs_5_0 入口 daozai_vs，ps_5_0 入口 daozai_fs）
    let vs = compile_hlsl(&hlsl_source, "daozai_vs", "vs_5_0")?;
    let ps = compile_hlsl(&hlsl_source, "daozai_fs", "ps_5_0")?;
    Ok(TranslatedShaders { vs, ps })
}

#[cfg(not(windows))]
pub(crate) fn translate_wgsl_to_shaders(
    _plugin_source: &str,
) -> std::result::Result<TranslatedShaders, String> {
    Err("WGSL→DXBC 转译仅支持 Windows".to_owned())
}

#[cfg(windows)]
fn compile_hlsl(hlsl: &str, entry: &str, target: &str) -> std::result::Result<Vec<u8>, String> {
    use windows::core::s;
    use windows::Win32::Graphics::Direct3D::Fxc::D3DCompile;
    use windows::Win32::Graphics::Direct3D::ID3DBlob;

    let mut code: Option<ID3DBlob> = None;
    let mut errors: Option<ID3DBlob> = None;
    // D3DCompile 要的是 NUL 结尾的入口名。Rust &str 不带 NUL，
    // 直接 PCSTR(entry.as_ptr()) 会读到字符串后面的垃圾（曾导致
    // "daozai_fsCNY: entrypoint not found"）。用 CString 保证结尾。
    let entry_c = std::ffi::CString::new(entry)
        .map_err(|_| "材质入口名含 NUL 字节".to_owned())?;
    let entry_w = windows::core::PCSTR(entry_c.as_ptr().cast::<u8>());
    let target_w = match target {
        "vs_5_0" => s!("vs_5_0"),
        _ => s!("ps_5_0"),
    };
    let result = unsafe {
        D3DCompile(
            hlsl.as_ptr().cast(),
            hlsl.len(),
            None,
            None,
            None,
            entry_w,
            target_w,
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
                std::str::from_utf8(std::slice::from_raw_parts(
                    blob.GetBufferPointer().cast::<u8>(),
                    blob.GetBufferSize(),
                ))
                .unwrap_or("")
                .trim_matches('\0')
                .trim()
                .to_owned()
            })
            .unwrap_or_default();
        return Err(format!("HLSL 编译失败（{entry} / {target}）：{error:?}\n{detail}"));
    }
    let blob = code.ok_or_else(|| "HLSL 编译未产出 DXBC".to_owned())?;
    let bytes = unsafe {
        std::slice::from_raw_parts(
            blob.GetBufferPointer().cast::<u8>(),
            blob.GetBufferSize(),
        )
    }
    .to_vec();
    Ok(bytes)
}

/// 转译结果缓存：key 为插件源码 hash，避免逐帧重复转译。
static CACHE: Mutex<Option<(u64, TranslatedShaders)>> = Mutex::new(None);

pub(crate) fn translated_shaders(
    plugin_source: &str,
) -> std::result::Result<TranslatedShaders, String> {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    plugin_source.hash(&mut hasher);
    let key = hasher.finish();
    if let Ok(cache) = CACHE.lock() {
        if let Some((k, ref shaders)) = *cache {
            if k == key {
                return Ok(shaders.clone());
            }
        }
    }
    let shaders = translate_wgsl_to_shaders(plugin_source)?;
    if let Ok(mut cache) = CACHE.lock() {
        *cache = Some((key, shaders.clone()));
    }
    Ok(shaders)
}

/// 只取像素着色器 DXBC（安装校验/兼容旧调用）。
pub(crate) fn translated_dxbc(plugin_source: &str) -> std::result::Result<Vec<u8>, String> {
    translated_shaders(plugin_source).map(|s| s.ps)
}

#[cfg(all(test, windows))]
mod tests {
    #[test]
    fn prism_wave_translates_to_vs_and_ps_dxbc() {
        let shaders = super::translate_wgsl_to_shaders(
            include_str!("../../spike/fixtures/prism-wave-material.wgsl"))
            .expect("转译应成功");
        assert_eq!(&shaders.vs[..4], b"DXBC");
        assert_eq!(&shaders.ps[..4], b"DXBC");
        // 顶点着色器必须产出独立 DXBC（daozai_vs，顶原点 uv），不能只编 PS 复用内置 glass.vs。
        assert!(shaders.vs.len() > 500, "VS DXBC 过小：{}", shaders.vs.len());
        assert!(shaders.ps.len() > 1000, "PS DXBC 过小：{}", shaders.ps.len());
    }

    #[test]
    fn builtin_glass_lens_translates_to_vs_and_ps_dxbc() {
        // 上游内置玻璃透镜材质必须能走同一条 WGSL 转译链路。
        let shaders = super::translate_wgsl_to_shaders(include_str!("../../src/d3d12/material/glass_lens.wgsl"))
            .expect("玻璃透镜材质转译应成功");
        assert_eq!(&shaders.vs[..4], b"DXBC");
        assert_eq!(&shaders.ps[..4], b"DXBC");
        assert!(shaders.ps.len() > 1000, "玻璃透镜 PS DXBC 过小：{}", shaders.ps.len());
    }
}
