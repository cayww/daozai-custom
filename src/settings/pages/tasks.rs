//! [daozai-custom] 设置页解耦：待办与置物(4)。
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
    pub(crate) fn tab_tasks(&mut self, ui: &mut egui::Ui) {
    let on=self.settings_feature_header(ui,crate::app::TODO_PAGE,crate::t!("sp_pages.task_lists_and_due_alerts"),|_,_|{});
    #[cfg(feature="sdk-js")]
    self.plugins.settings(ui,"tasks",on);
    ui.add_space(12.0);
    let on=self.settings_feature_header(ui,crate::app::SHELF_PAGE,crate::t!("extras.temporary_file_shelf_and_clipboard"),|_,_|{});
    ui.add_enabled_ui(on,|ui|{
        settings_card(ui,|ui|{
            ui.label(egui::RichText::new(crate::t!("extras.items_removing_an_item_keeps_the_original_file", arg0 = self.shelf.items.len())).size(12.0).color(settings_color(ui.ctx(),Color32::from_gray(180),Color32::from_gray(75))));
            ui.separator();
            setting_row(ui,crate::t!("extras.clipboard_history"),crate::t!("extras.view_and_re_copy_recent_text_in_the_shelf_s_clip"),&mut self.settings.clipboard_history);
            settings_hint(ui,&crate::t!("extras.keep_the_last_entries_on_this_pc_items_marked_as", arg0 = crate::clipboard::MAX_RECENT));
            if ui.button(crate::t!("extras.open_clipboard")).clicked(){self.settings_open=false;self.shelf_tab=1;self.show_page(3);}
        });
    });
    }
}
