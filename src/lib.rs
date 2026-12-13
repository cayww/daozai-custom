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

// 领域模块分组：顶层只保留 crate 根与入口；原 crate 路径由下面的 re-export 保留。
pub mod core;
pub mod features;
pub mod render;
pub mod shell;
pub mod state;
pub mod ui;
#[cfg(feature="sdk-js")]
#[path="shell/local_plugins_root.rs"]
pub mod local_plugins_root;
#[cfg(feature="sdk-js")]
pub use local_plugins_root::local as local_plugins;
#[cfg(feature="sdk-js")]
pub use local_plugins_root as sdk_spike;
pub use ui::display_layout;
pub use features::diagnostics_tool;
pub use ui::rtl_text;
// 上游 v0.6.70 插件体系（集市/通知/状态插件）；GPU 材质插件（sdk-material）不启用，
// 液态玻璃仍走定制 D3D11 栈。各模块物理归位到 plugins/，这里保留原 crate 路径。
pub(crate) mod plugins;
#[cfg(windows)]
pub(crate) use plugins::{plugin_notice, plugin_notice_settings, plugin_notice_ui};
#[cfg(feature = "sdk-js")]
pub(crate) use plugins::{plugin_canvas, plugin_canvas_ui, plugin_setting_catalog, plugin_status, plugin_status_ui, quota_plugin};
#[cfg(all(windows, feature = "sdk-js"))]
pub(crate) use shell::codex_live_ui;
pub use ui::poll_clock;
pub use ui::resources;
pub use render::anim;
pub use render::oled_shift;
pub use core::app;
pub mod time_island;
#[cfg(windows)]
pub mod mcp;
pub use features::messenger;
pub use shell::child_process;
pub(crate) use ui::settings_window;
#[cfg(windows)]
pub mod settings;
pub use settings::pages as settings_pages;
pub use settings::widgets as settings_widgets;
pub use features::bt;
pub mod calendar;
pub use calendar::{lunar_calendar, resident_date};
pub(crate) use calendar::{calendar_editor, local_calendar};
pub use render::glass;
pub use render::skin_paint;
pub use render::icons;
pub use ui::input;
pub mod media;
pub use media::{lyrics, music_volume, smtc};
pub(crate) use media::lyrics_style;
pub mod mail;
pub use mail::{mail_format, mail_manage};
pub(crate) use mail::{mail_manage_ui, mail_privacy, mail_reader};
pub use shell::clipboard;
pub use ui::side_dock;
pub(crate) use ui::task_picker;
pub use core::model;
pub mod page;
pub use page::registry as page_registry;
pub use page::view as page_view;
pub use page::content as pages;
pub use page::quota as quota_ui;
pub use page::weather as weather_ui;
pub use page::performance as performance_ui;
pub use page::wireless as bluetooth_ui;
pub use page::calendar as calendar_ui;
pub use state::island_status;
pub mod status;
pub use core::maa;
pub use core::locale;
pub use state::otp;
pub use features::quota;
pub mod weather;
pub(crate) use weather::{qweather, weather_source_ui};
pub use shell::wallpaper;
pub(crate) use core::extras;
pub(crate) use features::pet;
pub(crate) use features::pet_expressions;
pub(crate) use ui::bar_layout;
pub use features::performance;
pub(crate) use ui::avoidance;
pub(crate) use ui::focus_bar;
#[cfg(windows)]
pub use render::backdrop;
pub use render::composition;
pub use render::layered;
pub use features::system;
pub mod paint;
pub use render::shape;
pub(crate) use render::fluid;
// egui 0.35 / D3D11 migration: WGSL/wgpu paint-callback replaced by HLSL layer.
#[cfg(windows)]
pub use shell::gpu_glass_stub;
#[path = "shell/gpu_glass_stub.rs"]
pub mod gpu_glass;
pub use shell::wgc;
#[cfg(windows)]
// D3D11 自绘栈（egui-directx11 移植到 windows 0.58）：WGC+HLSL 玻璃+egui+DComp
pub mod d3d11;
// 上游 v0.6.76/77 的 D3D12 / wgpu 材质栈，与 D3D11 自绘栈并存，按 feature 编译。
#[cfg(all(windows, feature = "d3d12"))]
pub mod d3d12;
pub use ui::theme;
pub use ui::settings_theme;
pub(crate) use shell::updates;
#[cfg(windows)]
pub use updates::record_install_size;

pub use shell::bridge;
#[cfg(windows)]
pub mod agent;
#[cfg(windows)]
pub use agent::{agent_approval, agent_readonly, agent_session, agent_sqlite};
#[cfg(windows)]
pub use media::media_plugin;
pub use shell::native;
pub use shell::wechat;
pub use shell::tray;

#[cfg(test)]
pub(crate) use ui::ui_tests;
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
