//! 内置页面与设置分页的单一事实源。
//!
//! 以前页常量和页名表在 `app.rs`，设置 tab 常量在 `extras.rs`，
//! `PAGE_SETTINGS_TABS` 反向引用 extras，而 `settings_tab_module()` 又引用 app，
//! 形成双向依赖。这里把纯数据/纯映射收拢到一处；`app.rs` / `extras.rs`
//! 只做再导出，保持既有调用点不变。

/// 内置页数量，同时是 `Settings.visible_pages` / `hidden_settings_pages` / `page_order` 的数组长度。
pub const BUILTIN_PAGE_COUNT: usize = 12;

pub const MUSIC_PAGE: usize = 0;
pub const FOCUS_PAGE: usize = 1;
pub const WATER_PAGE: usize = 2;
pub const SHELF_PAGE: usize = 3;
pub const TODO_PAGE: usize = 4;
pub const MAIL_PAGE: usize = 5;
pub const QUOTA_PAGE: usize = 6;
pub const CALENDAR_PAGE: usize = 7;
pub const WEATHER_PAGE: usize = 8;
pub(crate) const PERFORMANCE_PAGE: usize = 9;
pub const BLUETOOTH_PAGE: usize = 10;
pub const TIME_ISLAND_PAGE: usize = 11;

pub const PAGE_NAMES: [&str; BUILTIN_PAGE_COUNT] = [
    "音乐", "专注", "健康", "置物架", "待办", "邮箱", "AI 额度", "日程", "天气", "系统性能", "无线设备", "时光岛",
];
pub(crate) const PAGE_NAMES_ENGLISH: [&str; BUILTIN_PAGE_COUNT] = [
    "Music", "Focus", "Health", "Shelf", "Tasks", "Mail", "AI Usage", "Calendar", "Weather", "Performance", "Wireless", "Time Isle",
];
pub(crate) const PAGE_SHORTCUT_KEYS: [&str; BUILTIN_PAGE_COUNT] = [
    "music", "focus", "health", "shelf", "tasks", "mail", "quota", "calendar", "weather",
    "performance", "wireless", "time_island",
];

/// 设置页分页序号。旧序号保持不变（岛上入口、测试都按序号跳转）。
pub(crate) const SETTINGS_TAB_PAGES: usize = 10;
pub(crate) const SETTINGS_TAB_WIRELESS: usize = 16;
pub(crate) const SETTINGS_TAB_APPEARANCE: usize = 13;
pub(crate) const SETTINGS_TAB_POSITION: usize = 14;
/// 系统性能（与上游 v0.6.70 编号一致）。
pub(crate) const SETTINGS_TAB_PERFORMANCE: usize = 15;
/// 本地定制页：手机连接/浏览器下载/MAA/液态玻璃配置集中于此。
pub(crate) const SETTINGS_TAB_CUSTOM: usize = 19;
/// 时光岛设置分页。
pub(crate) const SETTINGS_TAB_TIME_ISLAND: usize = 20;
#[cfg(feature = "sdk-js")]
pub(crate) const SETTINGS_TAB_PLUGINS: usize = 17;
#[cfg(feature = "sdk-js")]
pub(crate) const SETTINGS_TAB_PLUGIN_DETAIL: usize = 18;

/// 侧栏固定在底部的行数。插件、关于、自定义与集成；无 sdk-js 时插件不编译。
#[cfg(feature = "sdk-js")]
pub(crate) const SETTINGS_BOTTOM_ROWS: usize = 3;
#[cfg(not(feature = "sdk-js"))]
pub(crate) const SETTINGS_BOTTOM_ROWS: usize = 2;

/// 每个内置页的「设置 ›」跳转目标。
pub const PAGE_SETTINGS_TABS: [usize; BUILTIN_PAGE_COUNT] = [
    1, 2, 3, 5, 4, 7, 11, 8, 12, SETTINGS_TAB_PERFORMANCE, SETTINGS_TAB_WIRELESS, SETTINGS_TAB_TIME_ISLAND,
];

/// 设置分页对应的功能模块（页面序号）；常规、通知、关于、页面管理不属于任何模块。
pub(crate) fn settings_tab_module(tab: usize) -> Option<usize> {
    match tab {
        1 => Some(MUSIC_PAGE),
        2 => Some(FOCUS_PAGE),
        3 => Some(WATER_PAGE),
        4 => Some(TODO_PAGE),
        5 => Some(SHELF_PAGE),
        7 => Some(MAIL_PAGE),
        8 => Some(CALENDAR_PAGE),
        11 => Some(QUOTA_PAGE),
        12 => Some(WEATHER_PAGE),
        SETTINGS_TAB_PERFORMANCE => Some(PERFORMANCE_PAGE),
        SETTINGS_TAB_WIRELESS => Some(BLUETOOTH_PAGE),
        SETTINGS_TAB_TIME_ISLAND => Some(TIME_ISLAND_PAGE),
        _ => None,
    }
}

#[cfg(test)]
pub(crate) fn page_name(page: usize) -> &'static str {
    PAGE_NAMES.get(page).copied().unwrap_or("")
}

#[cfg(test)]
pub(crate) fn page_name_en(page: usize) -> &'static str {
    PAGE_NAMES_ENGLISH.get(page).copied().unwrap_or("")
}

#[cfg(test)]
pub(crate) fn page_shortcut_key(page: usize) -> &'static str {
    PAGE_SHORTCUT_KEYS.get(page).copied().unwrap_or("")
}

#[cfg(test)]
pub(crate) fn page_settings_tab(page: usize) -> Option<usize> {
    PAGE_SETTINGS_TABS.get(page).copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_page_has_consistent_metadata() {
        assert_eq!(PAGE_NAMES.len(), BUILTIN_PAGE_COUNT);
        assert_eq!(PAGE_NAMES_ENGLISH.len(), BUILTIN_PAGE_COUNT);
        assert_eq!(PAGE_SHORTCUT_KEYS.len(), BUILTIN_PAGE_COUNT);
        assert_eq!(PAGE_SETTINGS_TABS.len(), BUILTIN_PAGE_COUNT);
        for (page, _) in PAGE_NAMES.iter().enumerate() {
            assert!(!page_name(page).is_empty());
            assert!(!page_name_en(page).is_empty());
            assert!(!page_shortcut_key(page).is_empty());
            assert_eq!(settings_tab_module(page_settings_tab(page).unwrap()), Some(page));
        }
    }

    #[test]
    fn non_feature_tabs_have_no_module() {
        for tab in [SETTINGS_TAB_PAGES, SETTINGS_TAB_APPEARANCE, SETTINGS_TAB_POSITION, SETTINGS_TAB_CUSTOM, 9] {
            assert_eq!(settings_tab_module(tab), None);
        }
    }
}
