#![allow(deprecated)]
//! 上游 spike/local.rs 的宿主模块：提供它期望的 super::{Result,fail}。
//! 完整融合 d7659dc：同时暴露上游 Codex 任务/共享会话模块。
pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
pub fn fail(text: &str) -> Box<dyn std::error::Error> { text.to_owned().into() }
#[path="../../spike/local.rs"]
pub mod local;
#[path="../../spike/codex_tasks.rs"]
pub mod codex_tasks;
#[cfg(all(windows, feature="sdk-js"))]
#[path="../../spike/codex_live.rs"]
pub mod codex_live;
