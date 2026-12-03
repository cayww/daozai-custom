//! [daozai-custom] 设置页解耦：AI额度(11)。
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
    pub(crate) fn tab_quota(&mut self, ui: &mut egui::Ui) {
    let on=self.settings_feature_header(ui,crate::app::QUOTA_PAGE,crate::t!("extras.refresh_remaining_usage_every_3_minutes"),|_,_|{});
    ui.add_space(4.0);
    ui.add_enabled_ui(on,|ui|{
        self.quota_settings(ui);
        #[cfg(feature="sdk-js")]
        self.plugins.settings(ui,"quota",on);
    });
    }
}
