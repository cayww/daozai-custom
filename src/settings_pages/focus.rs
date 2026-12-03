//! [daozai-custom] 设置页解耦：专注与健康(2)。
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
    pub(crate) fn tab_focus(&mut self, ui: &mut egui::Ui) {
    let on=self.settings_feature_header(ui,crate::app::FOCUS_PAGE,crate::t!("extras.pomodoro_and_break_timers"),|_,_|{});
    ui.add_enabled_ui(on,|ui|{
        settings_card(ui,|ui|{
            setting_number(ui,crate::t!("extras.focus"),&mut self.settings.focus_minutes,1,180,crate::t!("extras.min"),1.0);
            ui.separator();
            setting_number(ui,crate::t!("app.break"),&mut self.settings.rest_minutes,1,60,crate::t!("extras.min"),1.0);
            settings_hint(ui,crate::t!("extras.changes_apply_to_the_next_phase"));
        });
    });
    ui.add_space(12.0);
    let on=self.settings_feature_header(ui,crate::app::WATER_PAGE,crate::t!("extras.hydration_and_stand_up_alerts"),|_,_|{});
    ui.add_enabled_ui(on,|ui|{
        settings_card(ui,|ui|{
            // 喝水：开关一行，数量与间隔紧随其后。
            let old_remind=self.water.remind;
            setting_row(ui,crate::t!("extras.hydration_alerts"),crate::t!("extras.dismiss_or_log_a_drink_to_reset_the_timer_alerts"),&mut self.water.remind);
            if self.water.remind!=old_remind{self.water.save();self.confirm_health_reminder(HealthReminder::Water);}
            ui.add_enabled_ui(self.water.remind,|ui|{
                setting_number(ui,crate::t!("extras.interval"),&mut self.settings.water_minutes,5,180,crate::t!("extras.min"),1.0);
                setting_number(ui,crate::t!("extras.serving_size"),&mut self.settings.serving_ml,50,1000," ml",25.0);
                if setting_number(ui,crate::t!("extras.daily_goal"),&mut self.water.goal_ml,500,6000," ml",50.0){self.water.save();}
            });
            ui.separator();
            let old_sit=self.settings.sit_remind;
            setting_row(ui,crate::t!("extras.stand_up_alerts"),crate::t!("extras.dismiss_the_alert_or_select_stood_up_to_reset_th"),&mut self.settings.sit_remind);
            if self.settings.sit_remind!=old_sit {self.confirm_health_reminder(HealthReminder::Sit);}
            ui.add_enabled_ui(self.settings.sit_remind,|ui|{
                setting_number(ui,crate::t!("extras.sitting_limit"),&mut self.settings.sit_minutes,15,180,crate::t!("extras.min"),1.0);
            });
            ui.separator();
            // 提醒时段与午休对喝水和久坐都生效。
            // 喝水和久坐提醒都关掉时，时段和午休不起作用，一起置灰。
            let any_reminder=self.water.remind||self.settings.sit_remind;
            ui.add_enabled_ui(any_reminder,|ui|{
                settings_control_row(ui,crate::t!("extras.alert_hours"),80.0,|ui|{
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center),|ui|{
                        // 区域宽度正好等于两个加减器加「至」，靠右放置后与上面单个加减器的右边缘对齐。
                        ui.allocate_ui_with_layout(egui::vec2(TIME_RANGE_HOURS_W,30.0),egui::Layout::left_to_right(egui::Align::Center),|ui|{
                            number_stepper(ui,&mut self.settings.water_start,0,23,crate::t!("extras.00"),1,48.0);
                            ui.label(crate::t!("extras.to"));
                            number_stepper(ui,&mut self.settings.water_end,0,24,crate::t!("extras.00"),1,48.0);
                        });
                    }).response
                });
                setting_row(ui,crate::t!("extras.pause_at_lunch"),crate::t!("extras.pause_hydration_and_stand_up_alerts_during_lunch"),&mut self.settings.lunch_rest);
                if self.settings.lunch_rest {
                    settings_control_row(ui,crate::t!("extras.lunch_break"),80.0,|ui|{
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center),|ui|{
                            ui.allocate_ui_with_layout(egui::vec2(TIME_RANGE_CLOCK_W,30.0),egui::Layout::left_to_right(egui::Align::Center),|ui|{
                                time_stepper(ui,&mut self.settings.lunch_start,"lunch-start");
                                ui.label(crate::t!("extras.to"));
                                time_stepper(ui,&mut self.settings.lunch_end,"lunch-end");
                            });
                        }).response
                    });
                }
                settings_hint(ui,crate::t!("extras.alert_hours_and_lunch_breaks_apply_to_both_hydra"));
            });
        });
    });
    }
}
