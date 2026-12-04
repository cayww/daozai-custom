//! 页面域：元数据注册表 + 页面视图描述。
//!
//! 目录化是解耦的第一步：页面元数据、视图表与各页面实现都收拢到这里；
//! `lib.rs` 用 `pub use` 保持旧模块路径可用，调用点无需立刻改。

pub mod calendar;
pub mod content;
pub mod performance;
pub mod quota;
pub mod registry;
pub mod view;
pub mod weather;
pub mod wireless;
