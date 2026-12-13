//! D3D12 / wgpu 材质栈（来自上游 v0.6.77 + PR #235 的定制优化）。
//!
//! 默认渲染始终优先走 D3D11 自绘栈；这一层只在 `--features d3d12` 时编译，
//! 且只服务于插件市场材质（WGSL）需要 D3D12 透明交换链的场景。
//! 依赖 vendored egui 0.31（别名 `eframe_d3d12`），不替换默认 egui 0.38。
//!
//! PR #235 中上游未采纳的优化已加回：DComp 预检 + 无 GDI 重定向窗口、
//! 无重绘请求时 `ControlFlow::Wait` 不忙等、`MemoryHints::Manual(8–64MB)`、
//! 停用分层读回（`wants_frames()` 恒 false，见 `native::Window`）。

pub mod graphics;
pub mod material;

pub use material::{Backdrop, CleanPlate, Geometry, Layer, Runtime, ScreenRect};

/// 当前材质栈使用的后端标识，供诊断信息显示。
pub const BACKEND_NAME: &str = "D3D12 (wgpu / egui 0.31 vendored)";
