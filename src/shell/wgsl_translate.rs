//! WGSL→HLSL→DXBC 通用转译：让市场 D3D12(WGSL) 材质包在 D3D11 栈编译。
//!
//! 流程：拼「上游 WGSL prelude + 插件 material.wgsl」→ naga parse/validate →
//! naga hlsl-out → d3dcompiler_47 编译 ps_5_0 → DXBC。
//!
//! 转译产物沿用上游 prelude 的绑定：`frame`=b0（Frame 布局）、
//! `backdrop`=t1、`backdrop_sampler`=s2；入口 `daozai_fs`。
//! 由 D3D11 runtime 的 WGSL 材质路径按此布局填 b0 并绑定 t1/s2。

use std::sync::Mutex;

/// 上游 WGSL 材质宿主 prelude（与 src/d3d12/material/prelude.wgsl 一致）。
/// naga 的 HLSL writer 不支持 `override`，这里把那一行改成 `const`。
const WGSL_PRELUDE: &str = include_str!("../d3d12/material/prelude.wgsl");

/// 转译入口：给插件 WGSL body，返回 ps_5_0 DXBC 字节。
#[cfg(windows)]
pub(crate) fn translate_wgsl_to_dxbc(plugin_source: &str) -> std::result::Result<Vec<u8>, String> {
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

    // === 临时诊断：真实 material 的 RGB，强制 alpha=1 ===
    // 岛体显示材质颜色 → rgb 正常、问题在材质返回的 alpha；
    // 岛体仍灰/黑 → 材质 rgb 算错。定位后回滚。
    let mut patched = hlsl_source;
    if let Some(pos) = patched.rfind("float4 daozai_fs(") {
        patched.truncate(pos);
        patched.push_str(
            "float4 daozai_fs(FragmentInput_daozai_fs i) : SV_Target0 {\n\
                float4 m = material(ConstructMaterialIn((i.uv_1 * frame.capture.zw), i.uv_1));\n\
                return float4(m.rgb, 1.0);\n\
            }\n",
        );
    }

    // 4. HLSL → DXBC（ps_5_0，入口 daozai_fs）
    compile_hlsl_ps(&patched, "daozai_fs")
}

#[cfg(not(windows))]
pub(crate) fn translate_wgsl_to_dxbc(_plugin_source: &str) -> std::result::Result<Vec<u8>, String> {
    Err("WGSL→DXBC 转译仅支持 Windows".to_owned())
}

#[cfg(windows)]
fn compile_hlsl_ps(hlsl: &str, entry: &str) -> std::result::Result<Vec<u8>, String> {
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
    let result = unsafe {
        D3DCompile(
            hlsl.as_ptr().cast(),
            hlsl.len(),
            None,
            None,
            None,
            entry_w,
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
                std::str::from_utf8(std::slice::from_raw_parts(
                    blob.GetBufferPointer().cast::<u8>(),
                    blob.GetBufferSize(),
                ))
                .unwrap_or("")
                .to_owned()
            })
            .unwrap_or_default();
        return Err(format!("HLSL 编译失败：{error:?}\n{detail}"));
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
static CACHE: Mutex<Option<(u64, Vec<u8>)>> = Mutex::new(None);

pub(crate) fn translated_dxbc(plugin_source: &str) -> std::result::Result<Vec<u8>, String> {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    plugin_source.hash(&mut hasher);
    let key = hasher.finish();
    if let Ok(cache) = CACHE.lock() {
        if let Some((k, ref dxbc)) = *cache {
            if k == key {
                return Ok(dxbc.clone());
            }
        }
    }
    let dxbc = translate_wgsl_to_dxbc(plugin_source)?;
    if let Ok(mut cache) = CACHE.lock() {
        *cache = Some((key, dxbc.clone()));
    }
    Ok(dxbc)
}
