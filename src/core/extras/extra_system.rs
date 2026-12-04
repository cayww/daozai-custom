//! App 的 system 相关方法。
use super::*;

impl App {
    /// 插件页导航：切设置页 / 打开插件独立设置 / 打开状态页。
    #[cfg(feature="sdk-js")]
    pub(crate) fn apply_plugin_navigation(&mut self, route: crate::local_plugins_root::local::SettingsNavigation) {
        use crate::local_plugins_root::local::SettingsNavigation;
        match route {
            SettingsNavigation::Tab(tab) => { self.settings_tab=tab; self.settings_plugin=None; }
            SettingsNavigation::Plugin(id) => self.open_plugin_settings(&id),
            SettingsNavigation::OpenStatus(_id) => { self.settings_tab=SETTINGS_TAB_PLUGINS; self.settings_plugin=None; }
        }
    }
    /// 本机电量的低电 / 充满提示，阈值与手机共用「低电提醒」设置。
    /// 首轮只记录不提示，避免每次启动都弹一条。
    pub(crate) fn pc_events(&mut self, now: Option<u8>, charging: bool) {
        let prev = self.pc_last;
        self.pc_last = Some(now);
        let Some(prev) = prev else {
            return;
        };
        if !self.settings.notifications {
            return;
        }
        let Some(low) = self.settings.low_battery_threshold() else {
            return;
        };
        let (title, body) = match (prev, now) {
            (Some(old), Some(level)) if old > low && level <= low => (
                format!("本机电量偏低 {level}%"),
                if charging {
                    "已接电源，正在充电".to_string()
                } else {
                    format!("低于 {low}%，建议接上电源")
                },
            ),
            (Some(old), Some(100)) if old < 100 && charging => (
                "本机已充满 100%".to_string(),
                "可以拔掉充电器了".to_string(),
            ),
            _ => return,
        };
        self.alert(title, body, usize::MAX, false);
    }
}
