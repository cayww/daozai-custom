#![allow(dead_code)]
use crate::app::App;
use crate::extras::{settings_card, settings_control_row, settings_hint, settings_label};
use crate::plugin_notice::{Bridge, Decision, Event};
use eframe::egui;

#[derive(Default)]
pub(crate) struct NoticeHost {
    bridge: Option<Bridge>,
    source_id: String,
    source_name: String,
    message: String,
    screen_locked: bool,
}

impl App {
    pub fn start_plugin_notices(&mut self, ctx: &egui::Context) {
        match Bridge::start(&crate::model::config_dir(), ctx.clone()) {
            Ok(bridge) => {
                bridge.display(
                    self.settings.notifications,
                    self.settings.notification_preview,
                );
                self.plugin_notice_host.bridge = Some(bridge);
            }
            Err(error) => self.plugin_notice_host.message = error,
        }
    }

    pub fn poll_plugin_notices(&mut self) {
        if let Some(bridge) = self
            .plugin_notice_host
            .bridge
            .as_ref()
            .filter(|bridge| !bridge.sources().is_empty())
        {
            bridge.display(
                self.settings.notifications,
                self.settings.notification_preview && !self.plugin_notice_host.screen_locked,
            );
            for event in bridge.drain() {
                self.receive_plugin_notice(event);
            }
        }
    }

    pub fn request_plugin_notice_open(&mut self, source: &str, id: &str, session: &str) {
        if !self.settings.notifications {
            return;
        }
        let sent = self
            .plugin_notice_host
            .bridge
            .as_ref()
            .is_some_and(|bridge| bridge.open_session(source, id, session).is_ok());
        if !sent {
            self.receive_plugin_notice(Event::Opened {
                source: source.to_owned(),
                id: id.to_owned(),
                ok: false,
            });
        }
    }

    pub(crate) fn set_plugin_notice_screen_locked(&mut self, locked: bool) {
        if self.plugin_notice_host.screen_locked == locked {
            return;
        }
        self.plugin_notice_host.screen_locked = locked;
        if let Some(bridge) = &self.plugin_notice_host.bridge {
            bridge.display(self.settings.notifications, self.settings.notification_preview && !locked);
        }
    }

    pub(crate) fn submit_plugin_notice_decision(&mut self, source: &str, id: &str, decision: Decision) -> bool {
        self.settings.notifications && self.settings.notification_preview
            && !self.plugin_notice_host.screen_locked
            && self.plugin_notice_host.bridge.as_ref().is_some_and(|bridge| bridge.decide(source, id, decision))
    }

    pub(crate) fn plugin_notice_settings(&mut self, ui: &mut egui::Ui) {
        let host = &mut self.plugin_notice_host;
        settings_label(ui, crate::t!("plugin_notice_settings.local_notification_sources"));
        let mut revoke = None;
        settings_card(ui, |ui| {
            let Some(bridge) = &mut host.bridge else {
                settings_hint(
                    ui,
                    if host.message.is_empty() {
                        crate::t!("plugin_notice_settings.local_connection_has_not_started")
                    } else {
                        &host.message
                    },
                );
                return;
            };
            settings_hint(
                ui,
                crate::t!("plugin_notice_settings.connected_apps_can_update_their_status_and_recei"),
            );
            for source in bridge.sources() {
                ui.push_id(&source.id, |ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button(crate::t!("plugin_notice_settings.revoke_access")).clicked() {
                            revoke = Some(source.id.clone());
                        }
                        if ui.button(crate::t!("plugin_notice_settings.copy_credentials_path")).clicked() {
                            let path = bridge.connection_file(&source.id);
                            ui.ctx().copy_text(path.to_string_lossy().into_owned());
                            host.message = crate::t!("plugin_notice_settings.credentials_path_copied").into();
                        }
                        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            ui.add(egui::Label::new(&source.name).truncate())
                                .on_hover_text(&source.id);
                        });
                    });
                });
                ui.separator();
            }
            settings_control_row(ui, crate::t!("plugin_notice_settings.source_id"), 104.0, |ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut host.source_id)
                        .char_limit(64)
                        .hint_text(crate::t!("plugin_notice_settings.source_id_e_g_author_tool")),
                )
            });
            settings_control_row(ui, crate::t!("plugin_notice_settings.display_name"), 104.0, |ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut host.source_name)
                        .char_limit(40)
                        .hint_text(crate::t!("plugin_notice_settings.name_shown_in_island_notifications")),
                )
            });
            let ready = !host.source_id.trim().is_empty() && !host.source_name.trim().is_empty();
            if ui
                .add_enabled(ready, egui::Button::new(crate::t!("plugin_notice_settings.authorize_source")))
                .clicked()
            {
                host.message =
                    match bridge.authorize(host.source_id.trim(), host.source_name.trim()) {
                        Ok(()) => {
                            host.source_id.clear();
                            host.source_name.clear();
                            crate::t!("plugin_notice_settings.access_granted_share_the_credentials_file_path_w").into()
                        }
                        Err(error) => error,
                    };
            }
            if let Some(id) = revoke.take() {
                host.message = match bridge.revoke(&id) {
                    Ok(()) => {
                        revoke = Some(id);
                        crate::t!("plugin_notice_settings.access_revoked").into()
                    }
                    Err(error) => error,
                };
            }
            if !host.message.is_empty() {
                settings_hint(ui, &host.message);
            }
        });
        if let Some(id) = revoke {
            self.remove_plugin_notice_source(&id);
        }
        if let Some(bridge) = &self.plugin_notice_host.bridge {
            bridge.display(
                self.settings.notifications,
                self.settings.notification_preview && !self.plugin_notice_host.screen_locked,
            );
        }
    }
}
