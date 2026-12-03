//! [daozai-custom] 设置页解耦：邮箱(7)。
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
    pub(crate) fn tab_mail(&mut self, ui: &mut egui::Ui) {
    let mut add_mail=false;
    let on=self.settings_feature_header(ui,crate::app::MAIL_PAGE,crate::t!("extras.mail_and_verification_code_alerts_with_an_icon_n"),|_,_|{});
    ui.add_enabled_ui(on,|ui|{
    settings_label(ui,crate::t!("extras.settings"));
    settings_card(ui,|ui|{
        setting_row(ui,crate::t!("extras.only_alert_for_verification_codes"),crate::t!("extras.applies_to_all_accounts_other_mail_still_appears"),&mut self.settings.mail_code_only_notifications);
        ui.separator();
        setting_row(ui,crate::t!("extras.highlight_verification_codes"),crate::t!("extras.show_a_large_code_on_the_island_click_to_copy"),&mut self.settings.mail_code);
        ui.separator();
        ui.add_enabled_ui(self.settings.mail_code,|ui|{
            setting_row(ui,crate::t!("extras.show_codes_while_hidden"),crate::t!("extras.briefly_show_new_codes_even_when_the_island_hide"),&mut self.settings.mail_code_popup);
        });
        ui.separator();
        let sync_before=self.settings.mail_sync_operations;
        ui.add_enabled_ui(self.mail.manage.pending.is_empty(),|ui|{
            setting_row(ui,crate::t!("extras.sync_mail_changes"),crate::t!("extras.sync_read_delete_and_restore_actions_to_your_mai"),&mut self.settings.mail_sync_operations);
        });
        if sync_before!=self.settings.mail_sync_operations{self.mail_manage_mode_changed();}
        ui.separator();
        ui.horizontal(|ui|{
            ui.vertical(|ui|{
                ui.spacing_mut().item_spacing.y=2.0;
                ui.label(egui::RichText::new(crate::t!("extras.meeting_alert_lead_time")).size(13.0).color(settings_color(ui.ctx(),Color32::WHITE,Color32::from_rgb(30,34,41))));
                ui.label(egui::RichText::new(crate::t!("extras.min_shared_with_calendar", arg0 = self.settings.mail_ics)).size(11.5).color(settings_color(ui.ctx(),Color32::from_gray(175),Color32::from_gray(90))));
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center),|ui|{if ui.button(crate::t!("extras.open_calendar_settings")).clicked(){self.settings_tab=8;}});
        });
        settings_advanced(ui,"settings-mail-advanced",|ui|{
            setting_choices(ui,crate::t!("extras.hide_codes"),&mut self.settings.mail_code_hide_seconds,[30,60,300],crate::t!("extras.s"));
            settings_hint(ui,crate::t!("extras.codes_with_a_shorter_expiration_hide_sooner_reve"));
            setting_choices(ui,crate::t!("extras.check_interval"),&mut self.settings.mail_interval,[60,120,300],crate::t!("extras.s"));
            settings_hint(ui,crate::t!("extras.accounts_with_push_get_mail_in_real_time_this_in"));
        });
    });
    ui.horizontal(|ui|{
        settings_label(ui,crate::t!("extras.mail_accounts"));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::BOTTOM),|ui|{if ui.button(crate::t!("extras.add_account")).clicked(){add_mail=true;}});
    });
    settings_card(ui,|ui|{
        if self.mail.accounts.is_empty(){ui.label(egui::RichText::new(crate::t!("extras.no_mail_account_yet_click_add_account_it_con")).size(12.0).color(settings_color(ui.ctx(),Color32::from_gray(195),Color32::from_gray(60))));}
        let total=self.mail.accounts.len();
        let(mut changed,mut remove,mut test)=(false,None,None);
        for i in 0..total{
            let(email,provider)=(self.mail.accounts[i].email.clone(),self.mail.accounts[i].provider);
            let status=self.mail.status_of(&email).label();
            let mut on=self.mail.accounts[i].enabled;
            if i>0{ui.separator();}
            ui.label(egui::RichText::new(&email).size(13.0).color(settings_color(ui.ctx(),Color32::WHITE,Color32::from_rgb(30,34,41))));
            ui.label(egui::RichText::new(format!("{} · {}",provider.label(),status)).size(12.0).color(settings_color(ui.ctx(),Color32::from_gray(180),Color32::from_gray(75))));
            ui.horizontal(|ui|{
                if ui.add_sized([66.0,30.0],egui::Button::new(crate::t!("extras.test"))).clicked(){test=Some(i);}
                if ui.add_sized([66.0,30.0],egui::Button::new(crate::t!("extras.remove"))).clicked(){remove=Some(i);}
                ui.add_space(8.0);
                ui.label(egui::RichText::new(crate::t!("extras.enabled")).size(12.0).color(settings_color(ui.ctx(),Color32::from_gray(190),Color32::from_gray(65))));
                if switch(ui,&mut on){self.mail.accounts[i].enabled=on;changed=true;}
            });
        }
        if changed{self.mail_accounts_changed();}
        if let Some(i)=remove{
            let email=self.mail.accounts[i].email.clone();
            let credential=self.mail.accounts[i].credential_key();
            self.mail.accounts.remove(i);
            crate::mail::secrets::delete(&credential);
            self.mail.status.remove(&email.to_ascii_lowercase());
            self.mail.note=crate::t!("extras.email_account_and_stored_credentials_removed", email = email);
            self.mail_accounts_changed();
        }
        if let Some(i)=test{
            let account=self.mail.accounts[i].clone();
            if let Err(error)=account.endpoint(){
                self.mail.note=error;
            }else{
            match crate::mail::secrets::load(&account.credential_key()){
                Ok(pass)=>{self.mail.testing=Some(account.email.clone());self.mail.note=crate::t!("extras.testing_connection", arg0 = account.email);self.pending.push(Cmd::MailTest(account,pass));}
                Err(e)=>self.mail.note=format!("{}：{e}",account.email),
            }
            }
        }
                                if !self.mail.note.is_empty(){ui.add_space(3.0);ui.add(egui::Label::new(egui::RichText::new(&self.mail.note).size(12.0).color(settings_color(ui.ctx(),Color32::from_gray(180),Color32::from_gray(75)))).wrap());}
    });
    });
    // 添加邮箱：一次性的长表单放进弹窗，页面上只保留账号列表。
    let form_id=egui::Id::unique("settings-mail-add");
    if add_mail {self.mail.form.open=true;}
    if self.mail.form.open {
        let mut close=false;
        let modal=egui::Modal::new(form_id).frame(settings_modal_frame(ui.ctx())).backdrop_color(Color32::from_black_alpha(110)).show(ui.ctx(),|ui|{
        ui.set_width(440.0);
        settings_apply_style(ui);if settings_modal_title(ui,crate::t!("extras.add_mail_account")){close=true;}
        ui.spacing_mut().item_spacing.y=8.0;
        settings_control_row(ui,crate::t!("extras.provider"),56.0,|ui|{
            let width=if crate::locale::is_english(){188.0}else{160.0};
            egui::ComboBox::from_id_salt("mail-provider").width(width).selected_text(self.mail.form.provider.label()).show_ui(ui,|ui|{
                for p in crate::mail::Provider::ALL{if ui.selectable_label(self.mail.form.provider==p,p.label()).clicked(){self.mail.form.provider=p;}}
            }).response
        });
        ui.add_space(5.0);
        let microsoft=self.mail.form.provider==crate::mail::Provider::Microsoft;
        ui.label(egui::RichText::new(if microsoft{crate::t!("extras.connect_a_microsoft_account")}else{crate::t!("extras.get_an_app_password_or_authorization_code")}).size(12.5).strong());
        ui.add(egui::Label::new(egui::RichText::new(self.mail.form.provider.hint()).size(12.0).color(settings_color(ui.ctx(),Color32::from_gray(200),Color32::from_gray(55)))).wrap());
        let (label,url)=self.mail.form.provider.setup_link();
        if !url.is_empty() && ui.link(label).clicked(){self.pending.push(Cmd::OpenUrl(url.into()));ui.ctx().request_repaint();}
        ui.add_space(8.0);
        if self.mail.form.provider==crate::mail::Provider::Custom {
            settings_control_row(ui,crate::t!("sp_mail.imap_host"),80.0,|ui|{ui.text_edit_singleline(&mut self.mail.form.custom.host)});
            settings_control_row(ui,crate::t!("sp_mail.tls_port"),80.0,|ui|{ui.add(egui::DragValue::new(&mut self.mail.form.custom.port).range(1..=65535))});
            settings_control_row(ui,crate::t!("sp_mail.username"),80.0,|ui|{ui.add(egui::TextEdit::singleline(&mut self.mail.form.custom.username).align(egui::Align2::LEFT_CENTER).hint_text(crate::t!("sp_mail.leave_blank_to_use_your_email_address")))});
        }
        if !microsoft{
        let input_width=(ui.available_width()-56.0-48.0-2.0*ui.spacing().item_spacing.x).max(100.0);
        settings_control_row(ui,crate::t!("local_ui.mail"),56.0,|ui|{
            ui.add_sized([input_width,30.0],egui::TextEdit::singleline(&mut self.mail.form.email).align(egui::Align2::LEFT_CENTER).hint_text(crate::t!("sp_mail.enter_email_address")))
        });
        let target=crate::mail::Account{custom:(self.mail.form.provider==crate::mail::Provider::Custom).then(||self.mail.form.custom.clone()),email:self.mail.form.email.clone(),provider:self.mail.form.provider,use_windows_proxy:self.mail.form.use_windows_proxy,enabled:true};
        let unsupported=target.endpoint().err().as_deref()==Some(crate::mail::MICROSOFT_UNSUPPORTED);
        if unsupported{ui.add(egui::Label::new(crate::mail::MICROSOFT_UNSUPPORTED).wrap());}
        ui.add_enabled_ui(!unsupported,|ui|{
        settings_control_row(ui,crate::t!("sp_mail.app_password"),56.0,|ui|{
            let field=ui.add_sized([input_width,30.0],egui::TextEdit::singleline(&mut self.mail.form.password).align(egui::Align2::LEFT_CENTER).password(!self.mail.form.show).hint_text(crate::t!("sp_mail.enter_mail_app_password")));
            if ui.add_sized([48.0,30.0],egui::Button::new(if self.mail.form.show{crate::t!("sp_calendar.hide")}else{crate::t!("local_ui.display")})).clicked(){self.mail.form.show=!self.mail.form.show;}
            field
        });
        ui.horizontal(|ui|{
            if ui.button(crate::t!("weather_source_ui.test_connection")).clicked(){
                let email=self.mail.form.email.trim().to_string();
                let target=crate::mail::Account{custom:(self.mail.form.provider==crate::mail::Provider::Custom).then(||self.mail.form.custom.clone()),email:email.clone(),provider:self.mail.form.provider,use_windows_proxy:self.mail.form.use_windows_proxy,enabled:true};
                if !email.contains('@'){self.mail.note=crate::t!("sp_mail.enter_an_email_address").into();}
                else if let Err(error)=target.endpoint(){self.mail.note=error;}
                else if self.mail.form.password.is_empty(){self.mail.note=crate::t!("sp_mail.enter_an_app_password_or_authorization_code").into();}
                else{
                    self.mail.testing=Some(email.clone());
                    self.mail.note=crate::t!("sp_mail.testing_connection", arg0 = email);
                    self.pending.push(Cmd::MailTest(crate::mail::Account {custom: (self.mail.form.provider==crate::mail::Provider::Custom).then(||self.mail.form.custom.clone()), email:email.clone(),provider:self.mail.form.provider,use_windows_proxy:self.mail.form.use_windows_proxy,enabled:true},self.mail.form.password.clone()));
                }
            }
            if ui.button(crate::t!("sp_mail.save_and_connect")).clicked(){
                let email=self.mail.form.email.trim().to_string();
                let target=crate::mail::Account{custom:(self.mail.form.provider==crate::mail::Provider::Custom).then(||self.mail.form.custom.clone()),email:email.clone(),provider:self.mail.form.provider,use_windows_proxy:self.mail.form.use_windows_proxy,enabled:true};
                if !email.contains('@'){self.mail.note=crate::t!("sp_mail.enter_an_email_address").into();}
                else if let Err(error)=target.endpoint(){self.mail.note=error;}
                else if self.mail.form.password.is_empty(){self.mail.note=crate::t!("sp_mail.enter_an_app_password_or_authorization_code").into();}
                else{
                    match crate::mail::secrets::save(&target.credential_key(),&self.mail.form.password){
                        Ok(())=>{
                            let account=crate::mail::Account {custom: (self.mail.form.provider==crate::mail::Provider::Custom).then(||self.mail.form.custom.clone()), email:email.clone(),provider:self.mail.form.provider,use_windows_proxy:self.mail.form.use_windows_proxy,enabled:true};
                            if let Some(slot)=self.mail.accounts.iter_mut().find(|a|a.email.eq_ignore_ascii_case(&email)){*slot=account;}else{self.mail.accounts.push(account);}
                            self.mail.form.password.clear();
                            self.mail.note=crate::t!("extras.email_saved_connecting", email = email);
                            self.mail_accounts_changed();
                        }
                        Err(e)=>self.mail.note=e,
                    }
                }
            }
        });
        ui.label(egui::RichText::new(crate::t!("extras.app_passwords_are_stored_in_windows_credential_m")).size(12.0).color(settings_color(ui.ctx(),Color32::from_gray(180),Color32::from_gray(75))));
        });
        }
                                if !self.mail.note.is_empty(){ui.add_space(3.0);ui.add(egui::Label::new(egui::RichText::new(&self.mail.note).size(12.0).color(settings_color(ui.ctx(),Color32::from_gray(180),Color32::from_gray(75)))).wrap());}
        });
        // 保存后弹窗保持打开，结果和「测试连接」都在这里；用户自己关闭。
        if close || modal.should_close() {self.mail.form.open=false;}
    }
    }
}
