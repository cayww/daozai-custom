//! [daozai-custom] 设置页解耦：插件。
//! 从 extras.rs::settings_ui 机械搬运，行为不变。插件 UI 调用点随本页一起搬入。

use eframe::egui;
use egui::Color32;
use crate::app::{App, Cmd, PAGE_NAMES};
use crate::extras::*;
#[allow(unused_imports)]
use crate::extras::{
    setting_number, number_stepper, setting_choices, settings_advanced, switch,
    settings_toggle_chip, settings_separator, island_size_slider, bridge_card_body,
    phone_link_snapshot, phone_link_installed,
    TIME_RANGE_HOURS_W, TIME_RANGE_CLOCK_W,
};
use crate::settings_theme::color as settings_color;

impl crate::app::App {
    pub(crate) fn tab_plugins(&mut self, ui: &mut egui::Ui) {
#[cfg(feature="sdk-js")]
    let tasks_on=self.module_on(crate::app::TODO_PAGE);
    let calendar_on=self.module_on(crate::app::CALENDAR_PAGE);
    let quota_on=self.quota_active();
    #[cfg(all(windows, feature="sdk-js"))]
    let active_material=self.plugins.selected_material_id().map(str::to_owned);
    #[cfg(not(all(windows, feature="sdk-js")))]
    let active_material: Option<String>=None;
    if let Some(route)=self.plugins.manage(ui,tasks_on,calendar_on,quota_on,active_material.as_deref()){
        self.apply_plugin_navigation(route);
    }
    }
}
