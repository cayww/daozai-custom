//! [daozai-custom] 设置页：时光岛(20)。
//! 说明页：时光岛开关 + 关联功能（天气/日程/待办）入口与状态。
//! 移植自上游 `24bb3156:src/extras.rs` 的 SETTINGS_TAB_TIME_ISLAND 分支。

use eframe::egui;
use egui::Color32;

/// 只读的一行说明（标题 + 描述），没有开关控件。
fn setting_row_text(ui: &mut egui::Ui, title: &str, description: &str, width: f32) {
    let ctx = &ui.ctx().clone();
    ui.vertical(|ui| {
        ui.set_width(width);
        ui.spacing_mut().item_spacing.y = 2.0;
        ui.add(
            egui::Label::new(
                egui::RichText::new(title)
                    .size(13.0)
                    .color(crate::settings_theme::color(ctx, Color32::WHITE, Color32::from_rgb(30, 34, 41))),
            )
            .wrap(),
        );
        if !description.is_empty() {
            ui.add(
                egui::Label::new(
                    egui::RichText::new(description)
                        .size(11.5)
                        .color(crate::settings_theme::color(ctx, Color32::from_gray(185), Color32::from_gray(82))),
                )
                .wrap(),
            );
        }
    });
}

impl crate::app::App {
    pub(crate) fn tab_time_island(&mut self, ui: &mut egui::Ui) {
        use crate::extras::{
            settings_card, settings_label, settings_separator, settings_state_chip,
        };
        use crate::page_registry::{
            CALENDAR_PAGE, PAGE_SETTINGS_TABS, TIME_ISLAND_PAGE, TODO_PAGE, WEATHER_PAGE,
        };

        let on = self.settings_feature_header(
            ui,
            TIME_ISLAND_PAGE,
            crate::tr!("拖动时间轴，查看天气与安排", "Drag through forecasts and plans"),
            |_, _| {},
        );
        settings_label(ui, crate::tr!("关联功能", "Connected features"));
        ui.add_enabled_ui(on, |ui| {
            settings_card(ui, |ui| {
                for (page, description) in [
                    (
                        WEATHER_PAGE,
                        crate::tr!("显示逐小时预报，关闭后仍有昼夜风景", "Show hourly forecasts. Day and night scenery stays visible when off."),
                    ),
                    (
                        CALENDAR_PAGE,
                        crate::tr!("查看未来 24 小时的日程，含全天安排", "See events in the next 24 hours, including all-day events"),
                    ),
                    (
                        TODO_PAGE,
                        crate::tr!("查看未完成的待办，含未设提醒的事项", "See unfinished tasks, including those without reminders"),
                    ),
                ] {
                    if page != WEATHER_PAGE {
                        settings_separator(ui);
                    }
                    ui.horizontal(|ui| {
                        let text_width = ui.available_width() - 140.0;
                        setting_row_text(ui, self.navigation_page_name(page), description, text_width);
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button(crate::tr!("设置 ›", "Settings ›")).clicked() {
                                self.settings_tab = PAGE_SETTINGS_TABS[page];
                            }
                            settings_state_chip(ui, self.module_on(page));
                        });
                    });
                }
            });
        });
    }
}
