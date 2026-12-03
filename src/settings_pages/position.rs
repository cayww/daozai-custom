//! [daozai-custom] 设置页解耦：位置。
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
    pub(crate) fn tab_position(&mut self, ui: &mut egui::Ui) {
    settings_card(ui,|ui|{
        let selected=self.displays.iter().find(|d|d.id==self.settings.display_id);
        let label=if self.settings.display_id.is_empty(){crate::t!("extras.primary_display")}else{selected.map_or(crate::t!("extras.display_disconnected"),|d|d.label.as_str())};
        settings_control_row(ui,crate::t!("extras.display"),56.0,|ui|{
            egui::ComboBox::from_id_salt("island-display").selected_text(label).width(ui.available_width().min(300.0)).truncate().show_ui(ui,|ui|{
                ui.selectable_value(&mut self.settings.display_id,String::new(),crate::t!("extras.primary_display"));
                for display in &self.displays {ui.selectable_value(&mut self.settings.display_id,display.id.clone(),&display.label);}
            }).response
        });
        // 只在所选屏幕断开时说明，平时不占位置。
        if !self.settings.display_id.is_empty()&&selected.is_none(){settings_hint(ui,crate::t!("extras.using_the_primary_display_until_the_selected_dis"));}
        ui.separator();
        // 停靠边缘：顶部为横向；左右为竖向排列，展开面板从边缘滑出。
        let docks:Vec<(crate::model::Dock,&str)>=crate::model::Dock::ALL.iter().map(|d|(*d,d.label())).collect();
        settings_control_row_right(ui,crate::t!("extras.dock"),|ui|{
            // 换边后偏移的含义变了（水平 ↔ 上下），回到居中。
            if settings_segmented(ui,&mut self.settings.dock,&docks,64.0) {self.settings.island_offset=0;}
        });
        if self.settings.dock.is_side() {settings_hint(ui,crate::t!("extras.side_docking_uses_a_vertical_layout_dock_at_the"));}
        let side=self.settings.dock.is_side();
        settings_control_row(ui,if side{crate::t!("extras.vertical")}else{crate::t!("extras.horizontal")},56.0,|ui|{
            ui.horizontal_wrapped(|ui|{
                let limit=crate::model::ISLAND_OFFSET_MAX;
                let offset=&mut self.settings.island_offset;
                let (less,more,less_tip,more_tip)=if side{("↑","↓",crate::t!("extras.move_up"),crate::t!("extras.move_down"))}else{("←","→",crate::t!("extras.move_left"),crate::t!("extras.move_right"))};
                if ui.add_enabled(*offset>-limit,egui::Button::new(less).min_size(egui::vec2(26.0,22.0))).on_hover_text(less_tip).clicked(){*offset=(*offset-5).max(-limit);}
                // 左侧微调按钮已占位，剩余宽度还要容纳右侧微调和恢复居中。
                ui.spacing_mut().slider_width=(ui.available_size_before_wrap().x-134.0).clamp(64.0,150.0);
                ui.add(egui::Slider::new(&mut *offset,-limit..=limit).show_value(false));
                if ui.add_enabled(*offset<limit,egui::Button::new(more).min_size(egui::vec2(26.0,22.0))).on_hover_text(more_tip).clicked(){*offset=(*offset+5).min(limit);}
                if ui.add_enabled(*offset!=0,egui::Button::new(crate::t!("extras.center"))).clicked(){*offset=0;}
            }).response
        });
        let offset=self.settings.island_offset;
        let (less,more)=if side{(crate::t!("extras.up"),crate::t!("extras.down"))}else{(crate::t!("extras.left"),crate::t!("extras.right"))};
        let position=match offset {0=>crate::t!("extras.centered").to_string(),o if o<0=>format!("{less} {}%",-o),o=>format!("{more} {o}%")};
        settings_hint(ui,&crate::t!("extras.position_position_drag_the_date_and_time_in_the", position = position));
        ui.separator();
        setting_row(ui,crate::t!("extras.top_bar"),crate::t!("extras.use_when_a_menu_bar_or_taskbar_is_docked_at_the"),&mut self.settings.avoid_top_bar);
        if self.settings.avoid_top_bar {
            settings_control_row_right(ui,crate::t!("extras.placement"),|ui|{
                settings_segmented(ui,&mut self.settings.top_bar_on_top,&[(false,crate::t!("extras.below_top_bar")),(true,crate::t!("extras.above_top_bar"))],90.0);
            });
            if self.settings.top_bar_on_top {
                settings_hint(ui,crate::t!("extras.the_island_appears_above_the_top_bar"));
            } else {
                let reserved=crate::display_layout::selected(&self.displays,&self.settings.display_id).map_or(0,|d|{
                    let b=crate::display_layout::placement_bounds(d,true);(b.top-d.bounds.top).max(0)
                });
                settings_hint(ui,&if reserved>0 {crate::t!("extras.top_bar_detected_the_island_moved_down_reserved", reserved = reserved)}else{crate::t!("extras.no_top_bar_detected_choose_above_top_bar_for_bar").to_string()});
            }
        }
    });
    }
}
