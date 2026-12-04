//! ui 领域模块分组；原 crate 路径由 lib.rs re-export 保留。
pub mod display_layout;
pub mod rtl_text;
pub mod poll_clock;
pub mod resources;
pub(crate) mod settings_window;
pub mod input;
pub mod side_dock;
pub(crate) mod task_picker;
pub(crate) mod bar_layout;
pub(crate) mod resident_settings;
pub(crate) mod avoidance;
pub(crate) mod focus_bar;
pub mod theme;
pub mod settings_theme;
#[cfg(test)]
pub(crate) mod ui_tests;
