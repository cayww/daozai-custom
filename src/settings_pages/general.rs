//! [daozai-custom] 设置页解耦：通用(0)。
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
    pub(crate) fn tab_general(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, autostart: crate::model::AutostartState) {
    settings_card(ui,|ui|{
        use crate::locale::Language;
        settings_control_row_right(ui,crate::t!("extras.language"),|ui|{
            let languages=[(Language::Chinese,"简体中文"),(Language::English,"English")];
            if settings_segmented(ui,&mut self.settings.language,&languages,74.0) {
                crate::locale::set(self.settings.language);
                ui.ctx().request_repaint();
                ui.ctx().request_repaint_of(egui::ViewportId::ROOT);
            }
        });
    });
    settings_label(ui,crate::t!("extras.settings_appearance"));
    settings_card(ui,|ui|{
        use crate::settings_theme::SettingsTheme;
        settings_control_row_right(ui,crate::t!("extras.theme"),|ui|{
            if settings_segmented(ui,&mut self.settings.settings_theme,&[(SettingsTheme::System,crate::t!("extras.system")),(SettingsTheme::Light,crate::t!("extras.light")),(SettingsTheme::Dark,crate::t!("extras.dark"))],52.0) {ui.ctx().request_repaint();}
        });
        settings_hint(ui,crate::t!("extras.applies_to_the_settings_window"));
    });
    settings_label(ui,crate::t!("extras.date_time"));
    settings_card(ui,|ui|{
        settings_control_row_right(ui,crate::t!("extras.time_format"),|ui|{settings_segmented(ui,&mut self.settings.clock_12h,&[(false,crate::t!("extras.24_hour")),(true,crate::t!("extras.12_hour"))],72.0);});
        settings_control_row_right(ui,crate::t!("extras.time_of_day"),|ui|{settings_segmented(ui,&mut self.settings.clock_period,&[(0,crate::t!("extras.hidden")),(1,crate::t!("extras.am_pm")),(2,crate::t!("extras.detailed"))],72.0);});
        if self.settings.clock_period==2 {settings_hint(ui,crate::t!("extras.detailed_labels_include_early_morning_morning_no"));}
        ui.separator();
        setting_row(ui,crate::t!("extras.show_seconds"),crate::t!("extras.show_time_as_14_32_08_desc"),&mut self.settings.clock_seconds);
    });
    settings_label(ui,crate::t!("extras.startup"));
    settings_card(ui,|ui|{
        use crate::model::AutostartState;
        let enabled=autostart==AutostartState::On;
        let mut a=enabled;
        // 被 Windows 禁用时开关显示为关，但要告诉用户去系统设置里重新启用。
        let hint=if autostart==AutostartState::DisabledByWindows {
            crate::t!("extras.windows_has_disabled_this_startup_entry_use_the")
        }else{""};
        setting_row(ui,crate::t!("extras.start_with_windows"),hint,&mut a);
        if a!=enabled{self.pending.push(Cmd::SetAutostart(a));}
        ui.separator();
        setting_row(ui,crate::t!("extras.hide_in_fullscreen"),crate::t!("extras.hide_the_island_in_fullscreen_health_reminde_desc"),&mut self.settings.hide_fullscreen);
    });
    self.avoidance.settings(ui,&mut self.settings);
    ui.add_space(8.0);
    settings_card(ui,|ui|{
        settings_advanced(ui,"settings-general-advanced",|ui|{
            let before=self.settings.render_compat;
            setting_row(ui,crate::t!("extras.compatibility_rendering_direct3d_12"),crate::t!("extras.enable_if_you_see_black_borders_flicker_or_crash"),&mut self.settings.render_compat);
            // 手动关闭后不再显示自动切换的原因；再次开启视为手动开启。
            if before!=self.settings.render_compat {self.settings.render_compat_reason.clear();}
            if !self.settings.render_compat_reason.is_empty() {settings_hint(ui,&self.settings.render_compat_reason);}
        });
        // 待重启的提示不折叠，收起「高级」也能看到。
        if self.settings.render_compat!=self.render_compat_running {
            ui.horizontal(|ui|{
                ui.label(egui::RichText::new(crate::t!("extras.restart_daozai_to_apply_compatibility_rendering")).size(12.0).color(Color32::from_rgb(230,150,40)));
                if ui.button(crate::t!("extras.restart_now")).clicked(){self.pending.push(Cmd::RestartApp);}
            });
        }
    });
    }
}
