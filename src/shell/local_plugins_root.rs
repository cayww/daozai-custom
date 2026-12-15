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

#[cfg(test)]
mod tests {
    use super::local::{
        blocked_plugin_id, blocked_plugin_message, CHRISTMAS_DESKTOP_PLUGIN_ID,
        LIQUID_GLASS_PLUGIN_ID,
    };

    #[test]
    fn blocks_builtin_liquid_glass_and_unsupported_christmas_desktop() {
        // 液态玻璃已内置 D3D11 实现；圣诞桌面缺少定制版底层子系统，两者都不接收。
        assert!(blocked_plugin_id(LIQUID_GLASS_PLUGIN_ID));
        assert!(blocked_plugin_id(CHRISTMAS_DESKTOP_PLUGIN_ID));
        assert!(blocked_plugin_id("cayww.liquid_glass"));
        assert!(!blocked_plugin_id("hxv1999.liquid-flow"));
        assert!(blocked_plugin_message(CHRISTMAS_DESKTOP_PLUGIN_ID).contains("圣诞桌面"));
        assert!(blocked_plugin_message(LIQUID_GLASS_PLUGIN_ID).contains("液态玻璃"));
        // 邮箱增强已内置，holo.mail-enhanced 及所有 mail.view 插件都屏蔽。
        assert!(blocked_plugin_id("holo.mail-enhanced"));
        assert!(blocked_plugin_message("holo.mail-enhanced").contains("邮箱"));
    }
}
