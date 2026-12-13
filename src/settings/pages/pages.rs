//! [daozai-custom] 设置页解耦：页面管理。
//! 从 extras.rs::settings_ui 机械搬运，行为不变。插件 UI 调用点随本页一起搬入。

use eframe::egui;
use egui::Color32;
use crate::page_registry::{PAGE_NAMES, PAGE_SETTINGS_TABS};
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
    pub(crate) fn tab_pages(&mut self, ui: &mut egui::Ui, _ctx: &egui::Context) {
    ui.label(egui::RichText::new(crate::t!("extras.choose_which_pages_and_status_items_to_show")).size(12.0).color(settings_color(ui.ctx(),Color32::from_gray(180),Color32::from_gray(75))));
    // 岛上显示：收起时的常驻内容在这里统一排序和开关；岛上歌词属于音乐的显示方式，在音乐页设置。
    settings_label(ui,crate::t!("extras.island_display"));
    settings_card(ui,|ui|{
        self.resident_order_settings(ui);
        ui.separator();
        setting_row(ui,crate::t!("extras.time"),crate::t!("extras.time_stays_visible_in_the_expanded_header"),&mut self.settings.show_clock);
        ui.separator();
        setting_row(ui,crate::t!("extras.computer_battery"),
            crate::t!("extras.show_this_computer_s_battery_level_hidden_if_it"),
            &mut self.settings.show_battery);
        ui.separator();
        resident_setting_row(ui,crate::t!("extras.weather"),crate::t!("extras.weather_icon_and_temperature_click_to_open_t_desc"),self.module_on(crate::app::WEATHER_PAGE),&mut self.settings.show_weather);
        ui.separator();
        resident_setting_row(ui,crate::t!("resident_settings.wireless_battery_levels"),crate::t!("extras.show_when_collapsed_up_to_two_devices_desc"),self.module_on(crate::app::BLUETOOTH_PAGE),&mut self.settings.show_bluetooth);
        ui.separator();
        ui.add_enabled_ui(self.module_on(crate::app::PERFORMANCE_PAGE),|ui|setting_row(ui,crate::t!("resident_settings.system_performance"),crate::t!("extras.click_a_pinned_metric_to_open_performance"),&mut self.settings.show_performance));
        ui.separator();
        let before=self.quota.config.compact;
        resident_setting_row(ui,crate::t!("extras.ai_usage"),crate::t!("extras.pinned_accounts_workbuddy_credits_first_deep_desc"),self.module_on(crate::app::QUOTA_PAGE),&mut self.quota.config.compact);
        if before!=self.quota.config.compact {self.quota.config.save();}
    });
    // [daozai-custom] 对齐上游 v0.6.74：插件设置块（输入状态灯/常驻组件等）是独立分组，
    // 不塞进「岛上显示」卡片里。
    #[cfg(feature="sdk-js")] self.plugins.settings(ui,"pages",true);
    settings_label(ui,crate::t!("extras.feature_pages"));
    settings_card(ui,|ui|{
        #[cfg(feature="sdk-js")]
        if self.plugins.page_shortcut_settings(ui,&mut self.settings.show_page_shortcuts,&mut self.settings.hide_page_arrows) { ui.separator(); }
        let descriptions=[crate::t!("extras.playback_controls_and_synced_lyrics"),crate::t!("extras.pomodoro_and_break_timers"),crate::t!("extras.hydration_and_stand_up_alerts"),crate::t!("sp_pages.temporarily_hold_files"),crate::t!("sp_pages.task_lists_and_due_alerts"),crate::t!("sp_pages.mail_summaries_and_verification_codes"),crate::t!("sp_pages.remaining_ai_usage_and_account_switching"),crate::t!("extras.calendar_email_invitations_and_work_events"),crate::t!("extras.local_weather_and_a_seven_day_forecast"),crate::t!("sp_pages.performance_metrics"),crate::t!("sp_pages.bluetooth_devices"),crate::t!("time_island.description")];
        ui.label(egui::RichText::new(crate::t!("extras.drag_the_handle_on_the_left_to_reorder_disab")).size(11.5).color(settings_color(ui.ctx(),Color32::from_gray(180),Color32::from_gray(75))));
        #[derive(Clone)]
        struct PageDrag(usize);
        let mut movement=None;
        let mut jump=None;
        let row_w=ui.available_width();
        for (index,page) in self.settings.page_order.into_iter().enumerate() {
            if index>0 {ui.separator();}
            let mut visible=self.settings.visible_pages[page];
            let can_change=!visible || self.settings.visible_pages.iter().filter(|enabled|**enabled).count()>1;
            let row=ui.push_id(("page-order",page),|ui|ui.horizontal(|ui|{
                ui.set_max_width(row_w);
                let (rect,handle)=ui.allocate_exact_size(egui::vec2(20.0,40.0),egui::Sense::drag());
                for x in [-3.0,3.0] {for y in [-6.0,0.0,6.0] {
                    ui.painter().circle_filled(rect.center()+egui::vec2(x,y),1.4,settings_color(ui.ctx(),Color32::from_gray(155),Color32::from_gray(100)));
                }}
                handle.on_hover_cursor(egui::CursorIcon::Grab).dnd_set_drag_payload(PageDrag(page));
                // 每行右侧「设置 ›」直接跳到这个功能的设置页，开关仍在最右。
                let jump_w=58.0;
                ui.allocate_ui(egui::vec2((ui.available_width()-jump_w-ui.spacing().item_spacing.x).max(160.0),40.0),|ui|{
                    ui.add_enabled_ui(can_change,|ui|{setting_row(ui,PAGE_NAMES[page],descriptions[page],&mut visible);});
                });
                if ui.add_sized([jump_w,26.0],egui::Button::new(egui::RichText::new(crate::t!("extras.settings_arrow")).size(12.0)).frame(false)).on_hover_text(format!("打开「{}」设置",PAGE_NAMES[page])).clicked(){jump=Some(PAGE_SETTINGS_TABS[page]);}
            })).inner.response;
            // 整行是容器，标签/按钮会盖住指针；egui 的 `contains_pointer` /
            // `container_contains_pointer` 在这里都会漏判（测试里父视口与子视口图层不同），
            // 所以直接按行矩形判断，再配合 DragAndDrop::payload/take_payload。
            let drop_here=ui.ctx().input(|i|i.pointer.latest_pos())
                .is_some_and(|pos|row.rect.contains(pos));
            let hover=if drop_here {egui::DragAndDrop::payload::<PageDrag>(ui.ctx())}else{None};
            let release=if drop_here && ui.ctx().input(|i|i.pointer.any_released()) {egui::DragAndDrop::take_payload::<PageDrag>(ui.ctx())}else{None};
            if let Some(payload)=hover {
                if payload.0!=page {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
                    let y=if self.settings.page_order.iter().position(|p|*p==payload.0).unwrap()<index {row.rect.bottom()}else{row.rect.top()};
                    ui.painter().line_segment([egui::pos2(row.rect.left(),y),egui::pos2(row.rect.right(),y)],egui::Stroke::new(2.0,Color32::from_rgb(70,150,255)));
                }
            }
            if let Some(payload)=release {movement=Some((payload.0,index));}
            if visible!=self.settings.visible_pages[page] {self.set_page_visible(page,visible);}
        }
        if let Some(tab)=jump {self.settings_tab=tab;}
        if let Some((page,to))=movement {
            let from=self.settings.page_order.iter().position(|p|*p==page).unwrap();
            if from<to {self.settings.page_order[from..=to].rotate_left(1);}
            else {self.settings.page_order[to..=from].rotate_right(1);}
        }
        if self.settings.visible_pages.iter().filter(|enabled|**enabled).count()==1 {
            ui.add_space(5.0);
            ui.label(egui::RichText::new(crate::t!("extras.keep_at_least_one_page_2")).size(11.0).color(settings_color(ui.ctx(),Color32::from_gray(180),Color32::from_gray(75))));
        }
    });
    #[cfg(feature="sdk-js")]
    {
        let plugin_ids:Vec<String>=self.plugins.status_page_preferences()
            .map(|(id,_,_,_)|id.to_owned()).collect();
        for id in plugin_ids {
            if let Some(route)=self.plugins.status_page_settings(ui,&id) {self.apply_plugin_navigation(route);}
        }
    }
    }
}
