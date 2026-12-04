//! 岛仔：Windows 顶部「灵动岛」。
//!
//! - `app` / `pages`：与平台无关的界面与动效（外壳与录制器共用）
//! - `anim` / `paint` / `shape` / `theme`：弹簧、矢量绘制、面板轮廓、配色字体
//! - `model` / `lyrics` / `smtc` / `icons`：数据、歌词、系统媒体、文件图标
//! - `native` / `tray`：仅 Windows 的窗口区域、命中穿透与托盘

// 外部 YAML 翻译表：编译时嵌入，运行时按 locale 查表。fallback 到中文（源语言）。
rust_i18n::i18n!("locales", fallback = "zh-CN");

/// 按当前语言取译文，返回 &'static str（译文来自编译期嵌入的静态表）。
/// 查不到时返回 key 本身（中文文案当 key，天然可读的 fallback）。
#[doc(hidden)]
pub fn _tr(key: &'static str) -> &'static str {
    use std::borrow::Cow;
    // 用 locale.rs 的语言状态（测试下是 thread_local，互不干扰），不依赖 rust-i18n 的全局 locale。
    let locale = if crate::locale::is_english() { "en" } else { "zh-CN" };
    match crate::_rust_i18n_try_translate(locale, key) {
        Some(Cow::Borrowed(s)) => s,
        // Owned 只可能来自格式化变量（本宏不传变量），理论不可达；泄漏以保证 'static。
        Some(Cow::Owned(s)) => Box::leak(s.into_boxed_str()),
        None => key,
    }
}

/// 兼容旧 tr! 调用形态的查表宏：忽略第二参数（英文，仅作历史对照），按 key 查表。
#[macro_export]
macro_rules! t {
    ($key:literal) => { $crate::_tr($key) };
    ($key:literal, $($args:tt)*) => {
        rust_i18n::t!($key, locale = if crate::locale::is_english() { "en" } else { "zh-CN" }, $($args)*).to_string()
    };
}

#[cfg(feature="sdk-js")]
#[path="local_plugins_root.rs"]
pub mod local_plugins_root;
#[cfg(feature="sdk-js")]
pub use local_plugins_root::local as local_plugins;
#[cfg(feature="sdk-js")]
pub use local_plugins_root as sdk_spike;
pub mod display_layout;
pub mod diagnostics_tool;
pub mod rtl_text;
mod mail_privacy;
// 上游 v0.6.70 插件体系（集市/通知/状态插件）；GPU 材质插件（sdk-material）不启用，
// 液态玻璃仍走定制 D3D11 栈。
#[cfg(windows)]
mod plugin_notice;
#[cfg(windows)]
mod plugin_notice_settings;
#[cfg(windows)]
mod plugin_notice_ui;
#[cfg(all(windows, feature = "sdk-js"))]
mod codex_live_ui;
#[cfg(feature = "sdk-js")]
mod quota_plugin;
#[cfg(feature = "sdk-js")]
mod plugin_canvas;
#[cfg(feature = "sdk-js")]
mod plugin_canvas_ui;
#[cfg(feature = "sdk-js")]
mod plugin_setting_catalog;
#[cfg(feature = "sdk-js")]
mod plugin_status;
#[cfg(feature = "sdk-js")]
mod plugin_status_ui;
pub mod poll_clock;
pub mod resources;
pub mod anim;
pub mod oled_shift;
pub mod app;
pub mod messenger;
pub mod child_process;
mod settings_window;
#[cfg(windows)]
pub mod settings;
pub use settings::pages as settings_pages;
pub use settings::widgets as settings_widgets;
pub mod bt;
pub mod calendar;
pub mod core;
mod local_calendar;
mod calendar_editor;
pub mod glass;
pub mod skin_paint;
pub mod icons;
pub mod input;
pub mod lyrics;
// 上游 v0.6.73 歌词组合样式（插件提供）
pub(crate) mod lyrics_style;
pub mod mail;
pub mod mail_format;
mod mail_reader;
pub mod mail_manage;
mod mail_manage_ui;
pub mod clipboard;
pub mod side_dock;
mod task_picker;
pub mod model;
pub mod page;
pub use page::registry as page_registry;
pub use page::view as page_view;
pub use page::content as pages;
pub use page::quota as quota_ui;
pub use page::weather as weather_ui;
pub use page::performance as performance_ui;
pub use page::wireless as bluetooth_ui;
pub use page::calendar as calendar_ui;
pub mod island_status;
pub mod status;
pub mod state;
pub mod maa;
pub mod locale;
pub mod otp;
pub mod quota;
pub mod weather;
pub mod wallpaper;
mod weather_source_ui;
mod qweather;
mod extras;
mod pet;
mod pet_expressions;
mod bar_layout;
mod resident_settings;
pub mod lunar_calendar;
pub mod resident_date;
pub mod performance;
mod avoidance;
mod focus_bar;
#[cfg(windows)]
pub mod backdrop;
#[cfg(windows)]
pub mod composition;
#[cfg(windows)]
pub mod layered;
#[cfg(windows)]
pub mod system;
pub mod paint;
pub mod shape;
mod fluid;
#[cfg(windows)]
// egui 0.35 / D3D11 migration: WGSL/wgpu paint-callback replaced by HLSL layer.
pub mod gpu_glass_stub;
#[path = "gpu_glass_stub.rs"]
pub mod gpu_glass;
pub mod wgc;
#[cfg(windows)]
// D3D11 自绘栈（egui-directx11 移植到 windows 0.58）：WGC+HLSL 玻璃+egui+DComp
pub mod d3d11;
pub mod smtc;
pub mod music_volume;
pub mod theme;
pub mod settings_theme;
mod updates;
#[cfg(windows)]
pub use updates::record_install_size;

#[cfg(windows)]
pub mod bridge;
#[cfg(windows)]
pub mod agent_approval;
#[cfg(windows)]
pub mod agent_readonly;
#[cfg(windows)]
pub mod agent_session;
#[cfg(windows)]
pub mod agent_sqlite;
#[cfg(windows)]
pub mod media_plugin;
#[cfg(windows)]
pub mod native;
#[cfg(windows)]
pub mod wechat;
#[cfg(windows)]
pub mod tray;

#[cfg(test)]
mod ui_tests;
#[cfg(test)]
#[path = "bin/daozai-record/raster.rs"]
mod preview_raster;

/// 测试里共享的进程级原生资源锁。
///
/// `cargo test` 默认多线程跑同一个进程，而下面这些测试会建**真实窗口**并枚举
/// 「本进程的全部顶层窗口」或统计进程级 GDI 对象数——别的测试线程建出来的窗口
/// 会出现在自己的枚举结果里，表现为「同一进程多了一个主窗口」「诊断日志里混进
/// 别人的类名」「GDI 对象数偏多」。这些测试必须彼此串行。
#[cfg(test)]
pub(crate) mod test_locks {
    use std::sync::{Mutex, MutexGuard};

    static NATIVE_WINDOWS: Mutex<()> = Mutex::new(());

    /// 独占本进程的原生窗口/GDI 状态，直到 guard 被丢弃。
    pub(crate) fn native_windows() -> MutexGuard<'static, ()> {
        NATIVE_WINDOWS.lock().unwrap_or_else(|error| error.into_inner())
    }

    static AUDIO_WORKER: Mutex<()> = Mutex::new(());

    /// 独占音量写盘的单一后台线程。占用它的测试会阻塞该线程数秒，
    /// 并行跑时后面的测试只能排队等，超时后报「Timeout」。
    pub(crate) fn audio_worker() -> MutexGuard<'static, ()> {
        AUDIO_WORKER.lock().unwrap_or_else(|error| error.into_inner())
    }

    static QUOTA_VALIDATION: Mutex<()> = Mutex::new(());

    /// 独占额度验证的进程级 VALIDATING 标志。两个测试都调 Connect::start*，
    /// 并行时后一个会被前一个的全局占位挡掉，报「上次验证仍在结束」。
    pub(crate) fn quota_validation() -> MutexGuard<'static, ()> {
        QUOTA_VALIDATION.lock().unwrap_or_else(|error| error.into_inner())
    }
}
