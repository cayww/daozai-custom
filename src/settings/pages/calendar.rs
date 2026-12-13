//! [daozai-custom] 设置页解耦：日程(8)。
//! 从 extras.rs::settings_ui 机械搬运，行为不变。插件 UI 调用点随本页一起搬入。

use eframe::egui;
use egui::Color32;
use crate::app::Cmd;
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
    pub(crate) fn tab_calendar(&mut self, ui: &mut egui::Ui) {
    ui.spacing_mut().item_spacing.y=4.0;
    let mut open_add=false;
    let on=self.settings_feature_header(ui,crate::app::CALENDAR_PAGE,crate::t!("extras.calendar_email_invitations_and_work_events"),|_,_|{});
    ui.add_enabled_ui(on,|ui|{
    #[cfg(windows)]
    {
        settings_label(ui, crate::t!("calendar.task_calendar_settings"));
        settings_card(ui, |ui| {
            setting_row(ui, crate::t!("calendar.read_caldav_tasks"),
                crate::t!("calendar.read_caldav_tasks_desc"), &mut self.settings.calendar_read_tasks);
            ui.separator();
            if let Some(config) = self.task_calendar.account.clone() {
                ui.label(crate::t!("calendar.task_calendar_connected_to", name = config.username));
                if ui.button(crate::t!("calendar.disconnect")).clicked() {
                    self.disconnect_task_calendar();
                }
            } else {
                ui.horizontal(|ui| {
                    ui.label(crate::t!("calendar.server"));
                    ui.add(egui::TextEdit::singleline(&mut self.task_calendar.form.server)
                        .desired_width(220.0).hint_text("https://dav.example.com/"));
                });
                ui.horizontal(|ui| {
                    ui.label(crate::t!("calendar.username"));
                    ui.add(egui::TextEdit::singleline(&mut self.task_calendar.form.username).desired_width(220.0));
                });
                ui.horizontal(|ui| {
                    ui.label(crate::t!("calendar.password"));
                    ui.add(egui::TextEdit::singleline(&mut self.task_calendar.form.password)
                        .desired_width(220.0).password(true));
                });
                let valid = !self.task_calendar.form.server.trim().is_empty()
                    && !self.task_calendar.form.username.trim().is_empty()
                    && !self.task_calendar.form.password.is_empty();
                if ui.add_enabled(valid, egui::Button::new(crate::t!("calendar.connect"))).clicked() {
                    let server = crate::calendar::normalize_server(&self.task_calendar.form.server);
                    if let Some(server) = server {
                        let config = crate::calendar::Config {
                            provider: crate::calendar::Provider::Custom,
                            username: self.task_calendar.form.username.trim().to_string(),
                            href: None,
                            server: Some(server),
                        };
                        self.test_task_calendar(config, self.task_calendar.form.password.clone());
                    } else {
                        self.task_calendar.note = crate::t!("calendar.invalid_calendar_server_address").to_string();
                        self.task_calendar.note_error = true;
                    }
                }
            }
            if !self.task_calendar.note.is_empty() {
                settings_hint(ui, &self.task_calendar.note);
            }
            if !self.task_calendar.error.is_empty() {
                settings_hint(ui, &self.task_calendar.error);
            }
        });
    }
    settings_label(ui,crate::t!("extras.settings"));
    settings_card(ui,|ui|{
        setting_row(ui,crate::t!("extras.auto_sync"),crate::t!("extras.refresh_events_every_5_minutes_you_can_also_sync"),&mut self.settings.calendar_auto_sync);
        ui.separator();
        setting_choices(ui,crate::t!("extras.alert_lead"),&mut self.settings.mail_ics,[5,15,30],crate::t!("extras.min_2"));
        settings_hint(ui,crate::t!("extras.calendar_and_email_invitations_share_one_alert_p"));
    });
    #[cfg(feature="sdk-js")]
    self.plugins.settings(ui,"calendar",on);
    settings_label(ui,crate::t!("sp_calendar.calendar_account"));
    let mut import=false;
    settings_card(ui,|ui|{
    if let Some(cfg)=self.calendar.config.clone(){
            let n=self.calendar.events.len();
            // 一行：平台图标、名称与状态，右侧立即同步和断开。
            ui.horizontal(|ui|{
                let (rect,_)=ui.allocate_exact_size(egui::vec2(28.0,28.0),egui::Sense::hover());
                ui.painter().rect_filled(rect,7.0,Color32::from_rgb(51,112,255));
                ui.painter().text(rect.center(),egui::Align2::CENTER_CENTER,cfg.provider.label().chars().next().unwrap_or('日'),egui::FontId::proportional(13.0),Color32::WHITE);
                ui.vertical(|ui|{
                    ui.spacing_mut().item_spacing.y=2.0;
                    ui.label(egui::RichText::new(crate::t!("sp_calendar.last_synced", arg0 = cfg.provider.label(), arg1 = if self.calendar.last_sync.is_empty(){"—".to_string()}else{self.calendar.last_sync.clone()})).size(13.0).color(settings_color(ui.ctx(),Color32::WHITE,Color32::from_rgb(30,34,41))));
                    ui.label(egui::RichText::new(if self.calendar.connected{crate::t!("sp_calendar.connected_events", arg0 = n)}else if self.calendar.failures==0{crate::t!("sp_calendar.connecting").into()}else{crate::t!("sp_calendar.failed_known_events", arg0 = n)}).size(11.5).color(if self.calendar.connected{settings_color(ui.ctx(),Color32::from_rgb(120,220,160),Color32::from_rgb(24,121,64))}else{settings_color(ui.ctx(),Color32::from_rgb(240,180,110),Color32::from_rgb(145,89,12))}));
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center),|ui|{
                    if ui.add_enabled(!self.calendar.testing,egui::Button::new(crate::t!("extras.disconnect"))).clicked(){self.pending.push(Cmd::CalendarForget);}
                    if ui.button(crate::t!("extras.sync_now")).clicked(){self.calendar.note=crate::t!("extras.syncing").into();self.calendar.note_error=false;self.pending.push(Cmd::CalendarSync);}
                });
            });
            if let Some(feed)=self.calendar.feeds.iter().find(|feed|feed.config==cfg) {
                let status=if feed.month.loading {crate::t!("extras.syncing_this_month_s_events").to_owned()}
                    else if !feed.month.error.is_empty(){crate::t!("extras.monthly_sync_failed", arg0 = feed.month.error)}
                    else if feed.month.loaded==Some(self.calendar.view.month){crate::t!("extras.events", arg0 = self.calendar.view.month.format("%Y-%m"), arg1 = if feed.month.warning.is_empty(){crate::t!("extras.synced")}else{crate::t!("extras.loaded")}, arg2 = feed.month.events.len())}
                    else {String::new()};
                if !status.is_empty(){ui.add(egui::Label::new(egui::RichText::new(status).size(12.0)).wrap());}
                if !feed.month.warning.is_empty(){ui.add(egui::Label::new(egui::RichText::new(crate::t!("sp_calendar.some_events_not_synced", arg0 = feed.month.warning)).size(12.0).color(settings_color(ui.ctx(),Color32::from_rgb(238,181,91),Color32::from_rgb(139,88,12)))).wrap());}
            }
            if !self.calendar.warning.is_empty(){ui.add(egui::Label::new(egui::RichText::new(crate::t!("sp_calendar.sync_notice", arg0 = self.calendar.warning)).size(12.0).color(settings_color(ui.ctx(),Color32::from_rgb(238,181,91),Color32::from_rgb(139,88,12)))).wrap());}
            if !self.calendar.error.is_empty(){
                ui.add(egui::Label::new(egui::RichText::new(&self.calendar.error).size(12.0).color(settings_color(ui.ctx(),Color32::from_rgb(240,96,96),Color32::from_rgb(184,34,34)))).wrap());
            }
            ui.separator();
    }else{
        ui.label(egui::RichText::new(crate::t!("extras.connect_a_calendar_such_as_feishu_or_dingtalk_or")).size(12.0).color(settings_color(ui.ctx(),Color32::from_gray(195),Color32::from_gray(60))));
    }
    ui.horizontal(|ui|{
        if ui.button(if self.calendar.config.is_some(){crate::t!("extras.change_calendar")}else{crate::t!("extras.add_calendar")}).clicked(){open_add=true;}
        if ui.button(crate::t!("extras.import_ics")).clicked(){import=true;}
    });
    if !self.calendar.import_note.is_empty(){settings_hint(ui,&self.calendar.import_note);}
    });
    if import {self.pending.push(Cmd::CalendarImport);}
    });
    // 添加日历：选平台、填账号、获取方法、导入 .ics 都在弹窗里。
    let add_id=egui::Id::unique("settings-calendar-add");
    if open_add {self.calendar.form.open=true;self.calendar.form.guide_open=true;}
    if self.calendar.form.open {
        let mut close=false;
        // 合并上游后，连接成功关窗改由 app.rs 的 close_after_save
        // 在异步 Test 成功回调里处理；旧的 connected_before 快照已无用。
        let modal=egui::Modal::new(add_id.with("modal")).frame(settings_modal_frame(ui.ctx())).backdrop_color(Color32::from_black_alpha(110)).show(ui.ctx(),|ui|{
        ui.set_width(460.0);
        ui.spacing_mut().item_spacing.y=6.0;
        settings_apply_style(ui);if settings_modal_title(ui,crate::t!("sp_calendar.add_calendar")){close=true;}
        settings_label(ui,crate::t!("sp_calendar.calendar_provider"));
        egui::Frame::new().fill(settings_color(ui.ctx(),Color32::from_rgb(29,29,31),Color32::from_rgb(236,239,244))).corner_radius(8.0).inner_margin(3).show(ui,|ui|{
            ui.set_min_width(ui.available_width());
            ui.spacing_mut().item_spacing.x=2.0;
            // 六个平台分两行：飞书 / 钉钉 / 企业微信，iCloud / CalDAV / Exchange。
            let width=((ui.available_width()-4.0)/3.0).max(80.0);
            for row in crate::calendar::Provider::ALL.chunks(3){
                ui.horizontal(|ui|{
                    for &p in row{
                        let selected=self.calendar.form.provider==p;
                        let button=egui::Button::new(egui::RichText::new(p.label()).size(13.0).color(if selected{settings_color(ui.ctx(),Color32::WHITE,Color32::from_rgb(30,34,41))}else{settings_color(ui.ctx(),Color32::from_gray(190),Color32::from_gray(65))}))
                            .fill(if selected{settings_color(ui.ctx(),Color32::from_rgb(81,81,85),Color32::from_rgb(208,217,231))}else{Color32::TRANSPARENT})
                            .stroke(egui::Stroke::NONE).corner_radius(6.0);
                        let button=ui.add_enabled_ui(!self.calendar.testing,|ui|ui.add_sized([width,30.0],button)).inner;
                        let button=match p{
                            crate::calendar::Provider::ICloud=>button.on_hover_text(crate::t!("extras.apple_calendar_use_your_apple_id_and_an_app_spec")),
                            crate::calendar::Provider::Custom=>button.on_hover_text(crate::t!("extras.any_caldav_calendar_including_nextcloud_synology")),
                            crate::calendar::Provider::Exchange=>button.on_hover_text(crate::t!("extras.read_only_sync_for_company_or_third_party_exchan")),
                            _=>button,
                        };
                        if button.clicked() && !selected{
                            self.select_calendar_provider(p);
                        }
                    }
                });
            }
        });
        ui.add_space(7.0);
        ui.horizontal_top(|ui|{
            ui.allocate_ui_with_layout(egui::vec2(50.0,18.0),egui::Layout::left_to_right(egui::Align::Center),|ui|{ui.set_min_size(egui::vec2(50.0,18.0));ui.label(egui::RichText::new(crate::t!("extras.server")).size(12.0).color(settings_color(ui.ctx(),Color32::from_gray(180),Color32::from_gray(75))));});
            if self.calendar.form.provider.custom_server(){
                ui.add_sized([ui.available_width(),22.0],egui::TextEdit::singleline(&mut self.calendar.form.server).align(egui::Align2::LEFT_CENTER)
                    .hint_text(egui::RichText::new(self.calendar.form.provider.server_hint()).color(settings_color(ui.ctx(),Color32::from_gray(155),Color32::from_gray(100)))));
            }else{
                ui.add(egui::Label::new(egui::RichText::new(self.calendar.form.provider.server()).size(12.0).color(settings_color(ui.ctx(),Color32::from_gray(205),Color32::from_gray(55)))).wrap());
            }
        });
        settings_label(ui,crate::t!("extras.connect_account"));
        ui.scope(|ui|{
            ui.visuals_mut().extreme_bg_color=settings_color(ui.ctx(),Color32::from_rgb(25,25,28),Color32::from_rgb(244,246,249));
        let input_width=(ui.available_width()-50.0-48.0-2.0*ui.spacing().item_spacing.x).max(80.0);
            ui.horizontal(|ui|{
                ui.allocate_ui_with_layout(egui::vec2(50.0,30.0),egui::Layout::left_to_right(egui::Align::Center),|ui|{ui.set_min_size(egui::vec2(50.0,30.0));ui.label(egui::RichText::new(crate::t!("extras.username")).size(13.0).color(settings_color(ui.ctx(),Color32::from_gray(210),Color32::from_gray(55))));});
                let user=ui.add_sized([input_width,30.0],egui::TextEdit::singleline(&mut self.calendar.form.username).align(egui::Align2::LEFT_CENTER)
                    .hint_text(egui::RichText::new(crate::t!("extras.enter_a_username_or_paste_account_details")).color(settings_color(ui.ctx(),Color32::from_gray(155),Color32::from_gray(100)))));
                if user.changed(){
                    let pasted=self.calendar.form.username.clone();
                    if let Some((u,p))=crate::calendar::parse_paste(&pasted){
                        self.calendar.form.username=u;
                        self.calendar.form.password=p;
                        self.calendar.note=crate::t!("extras.filled_in_the_username_and_password_from_the_pas").into();
                        self.calendar.note_error=false;
                    }
                }
            });
            ui.add_space(5.0);
            ui.horizontal(|ui|{
                ui.allocate_ui_with_layout(egui::vec2(50.0,30.0),egui::Layout::left_to_right(egui::Align::Center),|ui|{ui.set_min_size(egui::vec2(50.0,30.0));ui.label(egui::RichText::new(crate::t!("extras.password")).size(13.0).color(settings_color(ui.ctx(),Color32::from_gray(210),Color32::from_gray(55))));});
                ui.add_sized([input_width,30.0],egui::TextEdit::singleline(&mut self.calendar.form.password).align(egui::Align2::LEFT_CENTER)
                    .password(!self.calendar.form.show).hint_text(egui::RichText::new(crate::t!("extras.enter_the_password_generated_by_the_platform")).color(settings_color(ui.ctx(),Color32::from_gray(155),Color32::from_gray(100)))));
                if ui.add_sized([48.0,30.0],egui::Button::new(if self.calendar.form.show{crate::t!("sp_calendar.hide")}else{crate::t!("local_ui.display")})).clicked(){self.calendar.form.show=!self.calendar.form.show;}
            });
        });
        ui.add_space(7.0);
        let guide=if self.calendar.form.guide_open{crate::t!("sp_calendar.how_do_i_get_my_username_and_password")}else{crate::t!("sp_calendar.how_do_i_get_my_username_and_password_2")};
        if ui.link(egui::RichText::new(guide).color(settings_color(ui.ctx(),Color32::from_rgb(120,185,245),Color32::from_rgb(26,100,177)))).clicked(){self.calendar.form.guide_open=!self.calendar.form.guide_open;}
        if self.calendar.form.guide_open{
            ui.add_space(4.0);
            for(i,step)in self.calendar.form.provider.guide().iter().enumerate(){
                ui.label(egui::RichText::new(format!("{}. {}",i+1,step)).size(12.0).color(settings_color(ui.ctx(),Color32::from_gray(200),Color32::from_gray(55))));
            }
        }
        ui.add_space(9.0);
        let busy=self.calendar.testing;
        let label=if busy{crate::t!("extras.testing_connection_2")}else{crate::t!("extras.test_and_save")};
        let btn=egui::Button::new(egui::RichText::new(label).size(13.0).strong().color(Color32::WHITE))
            .fill(if busy{settings_color(ui.ctx(),Color32::from_rgb(70,70,76),Color32::from_rgb(213,219,227))}else{Color32::from_rgb(45,105,165)})
            .corner_radius(7.0);
        if ui.add_enabled_ui(!busy,|ui|ui.add_sized([130.0,32.0],btn)).inner.clicked(){
            let user=self.calendar.form.username.trim().to_string();
            let custom=self.calendar.form.provider.custom_server();
            let server=crate::calendar::normalize_server(&self.calendar.form.server);
            if custom && server.is_none(){self.calendar.note=crate::t!("extras.enter_a_caldav_server_url_starting_with_https").into();self.calendar.note_error=true;}
            else if user.is_empty(){self.calendar.note=crate::t!("extras.enter_a_username").into();self.calendar.note_error=true;}
            else if self.calendar.form.password.is_empty(){self.calendar.note=crate::t!("extras.enter_a_password").into();self.calendar.note_error=true;}
            else{
                let cfg=crate::calendar::Config{provider:self.calendar.form.provider,username:user,href:None,server:if custom{server}else{None}};
                self.calendar.testing=true;
                self.calendar.form.close_after_save=true;
                self.calendar.test_password=self.calendar.form.password.clone();
                self.calendar.note=crate::t!("extras.connecting_to_calendar").into();
                self.calendar.note_error=false;
                self.pending.push(Cmd::CalendarTest(cfg,self.calendar.form.password.clone()));
            }
        }
        ui.add_space(5.0);
        ui.label(egui::RichText::new(crate::t!("extras.after_a_successful_connection_the_password_is_sa")).size(11.0).color(settings_color(ui.ctx(),Color32::from_gray(180),Color32::from_gray(75))));
        if !self.calendar.note.is_empty(){
            ui.add_space(5.0);
            let color=if self.calendar.note_error{settings_color(ui.ctx(),Color32::from_rgb(255,125,125),Color32::from_rgb(184,34,34))}else{settings_color(ui.ctx(),Color32::from_gray(210),Color32::from_gray(55))};
            ui.add(egui::Label::new(egui::RichText::new(&self.calendar.note).size(12.0).color(color)).wrap());
        }
        });
        if close || modal.should_close() {self.calendar.form.dismiss_add_dialog();}
    }
    }
}
