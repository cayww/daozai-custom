//! D3D12 启动配置：PR #235 中上游未采纳的内存 / 呈现节奏优化。
//!
//! 只在 `--features d3d12` 时编译。默认渲染仍是 D3D11 自绘栈；这里只服务于
//! 插件材质（WGSL）需要 D3D12 透明交换链的场景。

use std::ffi::OsString;

/// 岛仔同时存在的纹理只有几十张。DX12 按默认绑定上限（约 100 万项）预建描述符表要 ~61MB，
/// 压到 65536 项只占 ~4MB，仍有上千倍余量（PR #235 / 上游小内存块优化）。
const MAX_BINDINGS: u32 = 65_536;
const MEMHINTS_ENV: &str = "DAOZAI_WGPU_MEMHINTS";

fn hints_from_env(value: Option<&str>) -> eframe_d3d12::wgpu::MemoryHints {
    match value.map(str::trim) {
        Some("performance") => eframe_d3d12::wgpu::MemoryHints::Performance,
        Some("memory_usage") => eframe_d3d12::wgpu::MemoryHints::MemoryUsage,
        // PR #235 实测：Manual(8–64MB) 相比默认 Performance 工作集 −24%、提交砍半。
        _ => eframe_d3d12::wgpu::MemoryHints::Manual {
            suballocated_device_memory_block_size: (8 * 1024 * 1024)..(64 * 1024 * 1024),
        },
    }
}

/// 给 D3D12 材质栈应用 PR #235 的显存分配与描述符表优化。
pub fn configure(options: &mut eframe_d3d12::NativeOptions) {
    options.renderer = eframe_d3d12::Renderer::Wgpu;
    if let eframe_d3d12::egui_wgpu::WgpuSetup::CreateNew(setup) = &mut options.wgpu_options.wgpu_setup {
        let base_limits = setup.device_descriptor.clone();
        setup.device_descriptor = std::sync::Arc::new(move |adapter| {
            let base = base_limits(adapter);
            let limits = if adapter.get_info().backend == eframe_d3d12::wgpu::Backend::Gl {
                eframe_d3d12::wgpu::Limits::downlevel_webgl2_defaults()
            } else {
                base.required_limits.clone()
            };
            eframe_d3d12::wgpu::DeviceDescriptor {
                label: Some("daozai d3d12 material device (Manual 8-64MB)"),
                required_limits: eframe_d3d12::wgpu::Limits {
                    max_texture_dimension_2d: 8192,
                    max_non_sampler_bindings: MAX_BINDINGS,
                    ..limits
                },
                memory_hints: hints_from_env(
                    std::env::var(MEMHINTS_ENV).ok().as_deref(),
                ),
                ..base
            }
        });
    }
}

/// 建窗口前探测 DComp。预检通过才设置 `DAOZAI_DCOMP` 去掉 GDI 重定向表面；
/// 探测失败就保留普通 HWND 交换链，不会让窗口没有可绘制表面。
pub fn dcomp_available() -> bool {
    eframe_d3d12::egui_wgpu::winit::direct_composition_available()
}

/// `DAOZAI_DCOMP` 只在 D3D12 尝试期间有效。Drop 时恢复原值，避免关掉兼容渲染后
/// 新进程继承该变量、用没有 GDI 表面的窗口去跑 OpenGL（PR #235 修复的「岛体完全不出现」）。
pub struct DcompEnvGuard {
    saved: Option<OsString>,
}

impl DcompEnvGuard {
    pub fn new(enable: bool) -> Self {
        let saved = std::env::var_os("DAOZAI_DCOMP");
        if enable && dcomp_available() {
            std::env::set_var("DAOZAI_DCOMP", "1");
        } else {
            std::env::remove_var("DAOZAI_DCOMP");
        }
        Self { saved }
    }
}

impl Drop for DcompEnvGuard {
    fn drop(&mut self) {
        match &self.saved {
            Some(value) => std::env::set_var("DAOZAI_DCOMP", value),
            None => std::env::remove_var("DAOZAI_DCOMP"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manual_memory_hints_are_the_default_with_env_overrides() {
        assert!(matches!(
            hints_from_env(None),
            eframe_d3d12::wgpu::MemoryHints::Manual { .. }
        ));
        assert!(matches!(
            hints_from_env(Some(" performance ")),
            eframe_d3d12::wgpu::MemoryHints::Performance
        ));
        assert!(matches!(
            hints_from_env(Some("memory_usage")),
            eframe_d3d12::wgpu::MemoryHints::MemoryUsage
        ));
    }
}
