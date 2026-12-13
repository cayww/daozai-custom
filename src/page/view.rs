//! 内置页的统一视图描述：绘制 / 标题 / 正文高度。
//!
//! 这只是「三件套归一」的第一步：表本身持有函数指针，页面方法仍暂时留在原来的
//! `impl App` 文件里。下一步可以把每个 `draw_*` 的实现连同私有状态一起搬进独立模块。

use crate::app::{App, Cmd, Env, CALENDAR_H, PH, WEATHER_H};
use crate::page_registry::TODO_PAGE;
use crate::paint::Card;
use crate::theme;
use eframe::egui::Color32;

pub(crate) type DrawFn = fn(&mut App, &Card, &Card, &Env, &mut Vec<Cmd>);
pub(crate) type HeightFn = fn(&App) -> f32;
pub(crate) type TitleFn = fn(&App, &Card) -> Option<(&'static str, &'static str, Color32)>;

pub(crate) struct PageView {
    pub(crate) draw: DrawFn,
    pub(crate) height: HeightFn,
    pub(crate) title: TitleFn,
}

fn draw_music(app: &mut App, c: &Card, _header: &Card, env: &Env, cmds: &mut Vec<Cmd>) {
    if app.video_page() { app.page_video(c, env, cmds) } else { app.page_music(c, env, cmds) }
}
fn draw_focus(app: &mut App, c: &Card, header: &Card, env: &Env, _cmds: &mut Vec<Cmd>) {
    app.page_focus(c, header, env);
}
fn draw_water(app: &mut App, c: &Card, header: &Card, env: &Env, _cmds: &mut Vec<Cmd>) {
    app.page_water(c, header, env);
}
fn draw_shelf(app: &mut App, c: &Card, header: &Card, env: &Env, cmds: &mut Vec<Cmd>) {
    app.page_shelf(c, header, env, cmds);
}
fn draw_todo(app: &mut App, c: &Card, _header: &Card, env: &Env, cmds: &mut Vec<Cmd>) {
    app.page_todo(c, env, cmds);
    #[cfg(feature = "sdk-js")]
    if app.plugins.has_card() && app.plugins.card(c) {
        app.settings_tab = crate::page_registry::PAGE_SETTINGS_TABS[TODO_PAGE];
        app.open_settings();
    }
}
fn draw_mail(app: &mut App, c: &Card, _header: &Card, env: &Env, cmds: &mut Vec<Cmd>) {
    app.page_mail(c, env, cmds);
}
fn draw_quota(app: &mut App, c: &Card, _header: &Card, _env: &Env, _cmds: &mut Vec<Cmd>) {
    app.page_quota(c);
}
fn draw_weather(app: &mut App, c: &Card, _header: &Card, env: &Env, cmds: &mut Vec<Cmd>) {
    app.page_weather(c, env, cmds);
}
fn draw_performance(app: &mut App, c: &Card, _header: &Card, _env: &Env, _cmds: &mut Vec<Cmd>) {
    app.page_performance(c);
}
fn draw_wireless(app: &mut App, c: &Card, _header: &Card, env: &Env, _cmds: &mut Vec<Cmd>) {
    app.page_wireless(c, env);
}
fn draw_calendar(app: &mut App, c: &Card, header: &Card, env: &Env, _cmds: &mut Vec<Cmd>) {
    app.page_calendar(c, header, env);
}
fn draw_time_island(app: &mut App, c: &Card, header: &Card, env: &Env, cmds: &mut Vec<Cmd>) {
    app.page_time_island(c, header, env, cmds);
}
fn draw_settings(app: &mut App, c: &Card, _header: &Card, _env: &Env, _cmds: &mut Vec<Cmd>) {
    app.page_settings(c);
}

fn height_default(_app: &App) -> f32 { PH }
fn height_quota(_app: &App) -> f32 { 176.0 }
fn height_mail(app: &App) -> f32 {
    if app.mail.open_uid.is_some() { 236.0 } else { PH }
}
fn height_todo(app: &App) -> f32 {
    #[cfg(feature = "sdk-js")]
    if app.plugins.has_card() { return PH + 46.0; }
    let _ = app;
    PH
}
fn height_calendar(_app: &App) -> f32 { CALENDAR_H }
fn height_weather(_app: &App) -> f32 { WEATHER_H }
fn height_performance(_app: &App) -> f32 { crate::performance_ui::PAGE_H }
fn height_wireless(_app: &App) -> f32 { 194.0 }
fn height_time_island(_app: &App) -> f32 { crate::time_island::HEIGHT }

/// 标题返回 None 表示该页自己画标题，外层不要再叠一层。
fn title_self_drawn(_app: &App, _c: &Card) -> Option<(&'static str, &'static str, Color32)> { None }
fn title_focus(_app: &App, _c: &Card) -> Option<(&'static str, &'static str, Color32)> {
    Some(("番茄", "专注", theme::RED_TOP))
}
fn title_todo(_app: &App, _c: &Card) -> Option<(&'static str, &'static str, Color32)> {
    Some(("待办", "清单", theme::GREEN))
}
fn title_mail(_app: &App, _c: &Card) -> Option<(&'static str, &'static str, Color32)> {
    Some(("邮箱", "", theme::CYAN))
}
fn title_quota(_app: &App, _c: &Card) -> Option<(&'static str, &'static str, Color32)> {
    Some(("AI", "额度", theme::SOFT_GREEN))
}
fn title_weather(app: &App, _c: &Card) -> Option<(&'static str, &'static str, Color32)> {
    if app.weather.solar_open {
        Some(("日出", "日落", theme::YELLOW))
    } else {
        Some(("当地", "天气", theme::CYAN))
    }
}
fn title_performance(_app: &App, _c: &Card) -> Option<(&'static str, &'static str, Color32)> {
    Some(("系统", "性能", crate::performance_ui::CPU_COLOR))
}
fn title_wireless(app: &App, _c: &Card) -> Option<(&'static str, &'static str, Color32)> {
    if app.wireless_focus.is_some() && app.wireless_devices.len() > 1 { None } else {
        Some(("无线", "设备", theme::CYAN))
    }
}
fn title_time_island(_app: &App, _c: &Card) -> Option<(&'static str, &'static str, Color32)> {
    Some(("时光", "岛", theme::CYAN))
}
fn title_settings(_app: &App, _c: &Card) -> Option<(&'static str, &'static str, Color32)> {
    Some(("岛仔", "设置", theme::WHITE))
}

const VIEWS: [PageView; 12] = [
    PageView { draw: draw_music, height: height_default, title: title_self_drawn },
    PageView { draw: draw_focus, height: height_default, title: title_focus },
    PageView { draw: draw_water, height: height_default, title: title_self_drawn },
    PageView { draw: draw_shelf, height: height_default, title: title_self_drawn },
    PageView { draw: draw_todo, height: height_todo, title: title_todo },
    PageView { draw: draw_mail, height: height_mail, title: title_mail },
    PageView { draw: draw_quota, height: height_quota, title: title_quota },
    PageView { draw: draw_calendar, height: height_calendar, title: title_self_drawn },
    PageView { draw: draw_weather, height: height_weather, title: title_weather },
    PageView { draw: draw_performance, height: height_performance, title: title_performance },
    PageView { draw: draw_wireless, height: height_wireless, title: title_wireless },
    PageView { draw: draw_time_island, height: height_time_island, title: title_time_island },
];

pub(crate) fn view(page: usize) -> Option<&'static PageView> {
    VIEWS.get(page)
}

pub(crate) fn fallback_view() -> &'static PageView {
    static SETTINGS: PageView = PageView { draw: draw_settings, height: height_default, title: title_settings };
    &SETTINGS
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_builtin_page_has_a_view() {
        assert_eq!(VIEWS.len(), crate::page_registry::BUILTIN_PAGE_COUNT);
        for page in 0..crate::page_registry::BUILTIN_PAGE_COUNT {
            assert!(view(page).is_some());
        }
        assert!(view(crate::page_registry::BUILTIN_PAGE_COUNT).is_none());
    }
}
