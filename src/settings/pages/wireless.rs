//! [daozai-custom] 设置页解耦：无线设备。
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
    pub(crate) fn tab_wireless(&mut self, ui: &mut egui::Ui) {
    let on=self.settings_feature_header(ui,crate::app::BLUETOOTH_PAGE,crate::t!("sp_wireless.bluetooth_battery_levels_and_2_4_ghz_receiver_status"),|_,_|{});
    #[cfg(feature="sdk-js")]
    self.plugins.wireless_settings(ui, &self.wireless_enhancement, on);
    ui.add_enabled_ui(on,|ui|{
        settings_label(ui,crate::t!("extras.always_on_the_island"));
        settings_card(ui,|ui|{
            setting_row(ui,crate::t!("extras.wireless_device_battery"),crate::t!("extras.show_when_collapsed_up_to_two_devices_desc"),&mut self.settings.show_bluetooth);
            if self.settings.show_bluetooth {
                settings_separator(ui);
                self.wireless_resident_settings(ui);
            }
        });
        settings_label(ui,crate::t!("extras.battery_alerts"));
        settings_card(ui,|ui|{
            setting_row(ui,crate::t!("extras.island_alerts"),crate::t!("extras.show_alerts_when_plugged_in_fully_charged_or_low"),&mut self.settings.bluetooth_battery_notifications);
        });
    });
    }
}
