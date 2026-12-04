//! 插件体系：通知、设置、画布与结构化状态。
//! 这里保留各模块原名，由 lib.rs 再导出成原来的 crate 路径，避免调用点变化。

#[cfg(windows)]
pub(crate) mod plugin_notice;
#[cfg(windows)]
pub(crate) mod plugin_notice_settings;
#[cfg(windows)]
pub(crate) mod plugin_notice_ui;
#[cfg(feature = "sdk-js")]
pub(crate) mod plugin_canvas;
#[cfg(feature = "sdk-js")]
pub(crate) mod plugin_canvas_ui;
#[cfg(feature = "sdk-js")]
pub(crate) mod plugin_setting_catalog;
#[cfg(feature = "sdk-js")]
pub(crate) mod plugin_status;
#[cfg(feature = "sdk-js")]
pub(crate) mod plugin_status_ui;
#[cfg(feature = "sdk-js")]
pub(crate) mod quota_plugin;
