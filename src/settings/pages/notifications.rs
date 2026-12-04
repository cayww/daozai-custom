//! [daozai-custom] 设置页解耦：消息提醒(6)。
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
    pub(crate) fn tab_notifications(&mut self, ui: &mut egui::Ui) {
    let sub=|ui:&mut egui::Ui,title:&str,description:&str,value:&mut bool|{
        ui.horizontal(|ui|{ui.add_space(22.0);ui.vertical(|ui|setting_row(ui,title,description,value));});
    };
    settings_label(ui,crate::t!("extras.alerts"));
    settings_card(ui,|ui|{
        setting_row(ui,crate::t!("extras.enable_alerts"),crate::t!("extras.show_alerts_for_hydration_focus_tasks_and_chat_a"),&mut self.settings.notifications);
        // 提醒方式由系统通知和提示音两个设置共同决定。
        ui.separator();
        ui.add_enabled_ui(self.settings.notifications,|ui|{
            let mut mode:u8=if !self.settings.system_notify{0}else if self.settings.sound{2}else{1};
            settings_control_row_right(ui,crate::t!("extras.delivery"),|ui|{settings_segmented(ui,&mut mode,&[(0,crate::t!("extras.island_only")),(1,crate::t!("extras.add_windows")),(2,crate::t!("extras.windows_sound"))],96.0);});
            settings_hint(ui,[crate::t!("extras.show_alerts_on_the_island_only"),crate::t!("extras.also_send_silent_alerts_to_windows_notification"),crate::t!("extras.also_send_windows_notifications_and_play_a_sound")][mode as usize]);
            self.settings.system_notify=mode>0;
            self.settings.sound=mode==2;
        });
    });
    settings_label(ui,crate::t!("extras.system_alerts"));
    settings_card(ui,|ui|{
        setting_row(ui,crate::t!("extras.system_status"),crate::t!("extras.volume_charging_network_and_keyboard_status"),&mut self.settings.system_hud);
        ui.add_enabled_ui(self.settings.system_hud,|ui|{
            sub(ui,crate::t!("extras.input_language_alerts"),crate::t!("extras.show_a_brief_alert_on_the_island_when_switching"),&mut self.settings.input_language_hud);
        });
        ui.separator();
        setting_row(ui,crate::t!("extras.bluetooth_connections"),crate::t!("extras.show_alerts_when_devices_connect_or_disconnect"),&mut self.settings.bluetooth_notifications);
    });
    // 聊天软件：一个软件一行、一个开关；附属选项缩进跟在所属软件下面。
    let master=self.settings.notifications;
    settings_label(ui,crate::t!("extras.chat_apps"));
    if !master {
        ui.label(egui::RichText::new(crate::t!("extras.turn_on_alerts_to_receive_notifications_from_the")).size(12.0).color(Color32::from_rgb(230,150,40)));
    }
    let mut open_connect=false;
    settings_card(ui,|ui|{
        ui.add_enabled_ui(master,|ui|{
            setting_row(ui,crate::t!("extras.wechat"),crate::t!("extras.detects_taskbar_flashes_without_reading_contacts"),&mut self.settings.wechat_notifications);
            if self.settings.wechat_notifications {
                sub(ui,crate::t!("sp_notifications.open_from_the_tray"),crate::t!("sp_notifications.click_an_alert_to_open_wechat_when_it_is_in_the_syst"),&mut self.settings.wechat_tray_open);
            }
            if master && !self.messenger_status(crate::app::Messenger::Wechat).is_empty(){settings_hint(ui,&self.messenger_status(crate::app::Messenger::Wechat));}
            ui.separator();
            setting_row(ui,crate::t!("extras.wecom"),"",&mut self.settings.wecom_notifications);
            setting_row(ui,crate::t!("extras.feishu"),"",&mut self.settings.feishu_notifications);
            setting_row(ui,crate::t!("extras.dingtalk"),"",&mut self.settings.dingtalk_notifications);
            settings_hint(ui,crate::t!("extras.enable_taskbar_flashing_in_wecom_feishu_or_dingt"));
            for client in crate::messenger::Messenger::OFFICE {
                if client.enabled(&self.settings) && !self.messenger_status(client).is_empty(){settings_hint(ui,&self.messenger_status(client));}
            }
            ui.separator();
            ui.horizontal(|ui|{
                ui.vertical(|ui|{
                    ui.spacing_mut().item_spacing.y=2.0;
                    ui.label(egui::RichText::new(crate::t!("extras.qq_and_other_apps")).size(13.0).color(settings_color(ui.ctx(),Color32::WHITE,Color32::from_rgb(30,34,41))));
                    ui.label(egui::RichText::new(&self.listener_status).size(11.5).color(settings_color(ui.ctx(),Color32::from_gray(175),Color32::from_gray(90))));
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center),|ui|{
                    if self.settings.read_notifications {
                        if ui.button(if self.settings.qq_only{crate::t!("extras.disconnect_qq")}else{crate::t!("extras.disconnect_windows_notifications")}).clicked(){self.pending.push(Cmd::DisconnectNotifications);}
                    } else if ui.button(crate::t!("extras.connect")).clicked(){open_connect=true;}
                });
            });
            sub(ui,crate::t!("extras.show_notification_text"),crate::t!("extras.applies_to_qq_windows_notifications_and_local_in"),&mut self.settings.notification_preview);
            // 收到过通知的应用可能有几十个：默认收起，展开后用可点选的标签排成几行，不再一应用一行。
            let before_apps=self.notification_apps.items.clone();
            let total=self.notification_apps.items.len();
            if total>0 {
                let on_count=self.notification_apps.items.iter().filter(|(_,_,enabled)|*enabled).count();
                ui.horizontal(|ui|{ui.add_space(22.0);ui.vertical(|ui|{
                    egui::CollapsingHeader::new(egui::RichText::new(crate::t!("extras.apps_on_count_of_total_enabled", on_count = on_count, total = total)).size(12.5)).id_salt("settings-notification-apps").default_open(false).show(ui,|ui|{
                        ui.horizontal_wrapped(|ui|{
                            ui.spacing_mut().item_spacing=egui::vec2(6.0,6.0);
                            for (_,name,enabled) in &mut self.notification_apps.items {
                                if settings_toggle_chip(ui,name,*enabled).clicked(){*enabled=!*enabled;}
                            }
                        });
                        settings_hint(ui,crate::t!("extras.click_an_app_to_toggle_its_notifications_green_m"));
                    });
                });});
            }
            if before_apps!=self.notification_apps.items{self.notification_apps.save();}
        });
    });
    let connect_id=egui::Id::unique("settings-notify-connect");
    if open_connect {ui.ctx().data_mut(|d|d.insert_temp(connect_id,true));}
    if ui.ctx().data(|d|d.get_temp::<bool>(connect_id)).unwrap_or(false) {
        let mut close=false;
        let modal=egui::Modal::new(connect_id.with("modal")).frame(settings_modal_frame(ui.ctx())).backdrop_color(Color32::from_black_alpha(110)).show(ui.ctx(),|ui|{
            ui.set_width(360.0);
            settings_apply_style(ui);if settings_modal_title(ui,crate::t!("extras.connect_qq_and_other_apps")){close=true;}
            if ui.add_sized([ui.available_width(),30.0],egui::Button::new(crate::t!("extras.connect_only_qq"))).clicked(){self.pending.push(Cmd::RequestQqNotifications);close=true;}
            settings_hint(ui,crate::t!("extras.enable_windows_notifications_in_qq_new_alerts_ap"));
            ui.add_space(6.0);
            if ui.add_sized([ui.available_width(),30.0],egui::Button::new(crate::t!("extras.connect_all_app_notifications"))).clicked(){self.pending.push(Cmd::RequestNotifications);close=true;}
            settings_hint(ui,crate::t!("extras.only_receives_notifications_shown_in_windows_not"));
            ui.add_space(8.0);
            if ui.button(crate::t!("avoidance.cancel")).clicked(){close=true;}
        });
        if close || modal.should_close() {ui.ctx().data_mut(|d|d.remove::<bool>(connect_id));}
    }
    // [daozai-custom] 对齐上游 v0.6.74：消息提醒页补「本机通知来源」整块
    // （来源列表 + 来源 ID/显示名称授权 + 撤销授权）。模块早已存在，此前没在这里调用。
    #[cfg(windows)]
    self.plugin_notice_settings(ui);
    }
}
