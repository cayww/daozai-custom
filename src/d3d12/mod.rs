//! D3D12 / wgpu 材质栈（来自上游 v0.6.77）。
//!
//! 与定制版 D3D11 自绘栈共存：默认构建不启用；`--features d3d12` 时编译这一层。
//! 依赖 vendored egui 0.31（别名 `eframe_d3d12`），不替换默认 egui 0.38。

pub mod material;

pub use material::{Backdrop, CleanPlate, Geometry, Layer, Runtime, ScreenRect};

/// 当前材质栈使用的后端标识，供诊断信息显示。
pub const BACKEND_NAME: &str = "D3D12 (wgpu / egui 0.31 vendored)";
