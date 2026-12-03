//! [daozai-custom] 设置页解耦：关于(_)。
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
    pub(crate) fn tab_about(&mut self, ui: &mut egui::Ui) {
    settings_label(ui,crate::t!("extras.daozai"));
    settings_card(ui,|ui|{
        ui.horizontal(|ui|{
            ui.label(egui::RichText::new(crate::t!("extras.version", arg0 = env!("CARGO_PKG_VERSION"))).size(13.0));
            ui.add_space(8.0);
            ui.vertical(|ui|self.updates.ui(ui));
        });
        ui.separator();
        // 检测始终开启（不可关）；这个开关只控制是否自动下载并安装新版本。
        let before=self.settings.auto_update;
        setting_row(ui,crate::t!("extras.auto_update"),crate::t!("extras.auto_download_and_install_new_versions_on_de_desc"), &mut self.settings.auto_update);
        if before!=self.settings.auto_update{
            self.settings.save();
            self.updates.set_auto_update(self.settings.auto_update);
        }
        ui.label(egui::RichText::new(crate::t!("extras.a_desktop_companion_for_music_focus_reminder")).size(12.0).color(settings_color(ui.ctx(),Color32::from_gray(180),Color32::from_gray(75))));
        ui.horizontal_wrapped(|ui|{
            if ui.button(crate::t!("extras.open_data_folder")).clicked(){self.pending.push(Cmd::Open(crate::model::config_dir()));}
            if ui.button(crate::t!("extras.collect_diagnostics")).clicked(){
                // 另起 `daozai.exe --collect-diagnostics`：在新窗口里收集，诊断包保存到桌面并自动选中。
                if crate::diagnostics_tool::launch().is_err(){self.say(crate::t!("extras.could_not_open_diagnostics_launch_daozai_diagnos"));}
            }
            ui.label(egui::RichText::new(crate::t!("extras.device_icons_solar_icons_480_design")).size(11.0).color(settings_color(ui.ctx(),Color32::from_gray(150),Color32::from_gray(105))));
            if ui.link("CC BY 4.0").clicked(){self.pending.push(Cmd::OpenUrl("https://creativecommons.org/licenses/by/4.0/".into()));ui.ctx().request_repaint();}
        });
    });
    settings_label(ui,crate::t!("tray.about_daozai"));
    settings_card(ui,|ui| about_upstream(ui,&mut self.pending));
    }
}
