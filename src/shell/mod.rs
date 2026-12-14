//! shell 领域模块分组；原 crate 路径由 lib.rs re-export 保留。
#[cfg(all(windows, feature = "sdk-js"))]
pub(crate) mod codex_live_ui;
pub mod child_process;
pub mod clipboard;
pub mod wallpaper;
#[cfg(windows)]
pub mod gpu_glass_stub;
pub mod wgc;
pub(crate) mod updates;
#[cfg(windows)]
pub mod bridge;
#[cfg(windows)]
pub mod native;
#[cfg(windows)]
pub mod wechat;
#[cfg(windows)]
pub mod tray;
#[cfg(all(windows, feature="wgsl-translate"))]
pub(crate) mod wgsl_translate;
