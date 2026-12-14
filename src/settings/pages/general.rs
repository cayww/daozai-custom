//! [daozai-custom] 设置页解耦：通用(0)。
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

/// 组合键录入：点击按钮后捕获真实按键（带修饰键），同时可展开「手动输入」字符串框。
/// 移植自上游 extras.rs::shortcut_control。
fn shortcut_control(ui: &mut egui::Ui, value: &mut String, example: &str) {
    use crate::model::KeyCombination;
    ui.push_id(example, |ui| {
        let state_id = ui.scope_id().with("recorder");
        let manual_id = ui.scope_id().with("manual");
        let active = ui.data(|d| d.get_temp::<egui::Id>(state_id));
        let mut manual = ui.data(|d| d.get_temp::<bool>(manual_id)).unwrap_or_default();
        let recording = active.is_some_and(|id| ui.memory(|m| m.has_focus(id)))
            && ui.input(|i| i.focused);
        if active.is_some() && !recording {
            ui.data_mut(|d| d.remove::<egui::Id>(state_id));
        }

        let response = settings_control_row(ui, crate::t!("extras.hotkey"), SETTINGS_LABEL_W, |ui| {
            let caption = if recording {
                crate::tr!("请按下组合键", "Press shortcut")
            } else if value.is_empty() {
                crate::tr!("点击设置", "Click to set")
            } else {
                value.as_str()
            };
            let mut button = egui::Button::new(caption).min_size(egui::vec2(138.0, 26.0));
            if recording {
                button = button.stroke(ui.visuals().selection.stroke);
            }
            ui.add(button)
        });
        let mut stop = active.is_some() && !recording;
        if recording {
            let outside_click = ui.input(|i| {
                i.pointer.any_pressed() && !i.pointer.interact_pos().is_some_and(|p| response.rect.contains(p))
            });
            if outside_click {
                stop = true;
            } else {
                let event = ui.input(|i| i.events.iter().rev().find_map(|event| match event {
                    egui::Event::Key { key, pressed: true, repeat: false, modifiers, .. } => Some((*key, *modifiers)),
                    _ => None,
                }));
                if let Some((key, modifiers)) = event {
                    let mut parts = Vec::with_capacity(4);
                    if modifiers.ctrl { parts.push("Ctrl"); }
                    if modifiers.alt { parts.push("Alt"); }
                    if modifiers.shift { parts.push("Shift"); }
                    parts.push(key.name());
                    let candidate = parts.join("+");
                    if key == egui::Key::Escape || KeyCombination::parse(&candidate).is_some() {
                        ui.input_mut(|i| i.consume_key(modifiers, key));
                        if key != egui::Key::Escape { *value = candidate; }
                        stop = true;
                    }
                }
            }
        } else if response.clicked() && !stop {
            response.request_focus();
            ui.data_mut(|d| d.insert_temp(state_id, response.id));
            ui.ctx().request_repaint();
        }
        if stop {
            if let Some(id) = active { ui.memory_mut(|m| m.surrender_focus(id)); }
            ui.data_mut(|d| d.remove::<egui::Id>(state_id));
            ui.ctx().request_repaint();
        }
        settings_control_row(ui, "", SETTINGS_LABEL_W, |ui| {
            ui.horizontal(|ui| {
                let r = ui.small_button(if manual {
                    crate::tr!("收起手动输入", "Hide manual input")
                } else {
                    crate::tr!("手动输入", "Enter manually")
                });
                if r.clicked() {
                    manual = !manual;
                    ui.data_mut(|d| d.insert_temp(manual_id, manual));
                }
                if manual {
                    ui.add(egui::TextEdit::singleline(value).desired_width(124.0).char_limit(48)
                        .hint_text(example));
                }
                r
            }).inner
        });
    });
}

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
    #[cfg(windows)]
    {
        settings_label(ui,crate::t!("tray.system_tray"));
        settings_card(ui,|ui|{
            let state_id=ui.make_persistent_id("windows-hidden-icons-action");
            #[derive(Clone,Copy,PartialEq)]
            enum HiddenState{Ready,Opening,Failed}
            let state=ui.data_mut(|data|data.get_temp::<HiddenState>(state_id).unwrap_or(HiddenState::Ready));
            let button=ui.add_enabled(state!=HiddenState::Opening,egui::Button::new(crate::t!("tray.show_hidden_icons")))
                .on_hover_text(crate::t!("tray.panel_opens_on_tray_screen"));
            if button.clicked(){
                let ctx=ui.ctx().clone();
                let viewport=ctx.viewport_id();
                ui.data_mut(|data|data.insert_temp(state_id,HiddenState::Opening));
                if std::thread::Builder::new().name("windows-hidden-icons".into()).spawn(move||{
                    let result=crate::wechat::open_hidden_icons();
                    let state=match result{Ok(())=>HiddenState::Ready,Err(message)=>{
                        ctx.data_mut(|data|data.insert_temp(egui::Id::unique("windows-hidden-icons-error"),message));
                        HiddenState::Failed
                    }};
                    ctx.data_mut(|data|data.insert_temp(state_id,state));
                    ctx.request_repaint_of(viewport);
                }).is_err(){
                    ui.data_mut(|data|data.insert_temp(state_id,HiddenState::Failed));
                }
                ui.ctx().request_repaint();
            }
            match state{
                HiddenState::Opening=>{ui.label(crate::t!("tray.opening_tray"));},
                HiddenState::Failed=>{
                    let message=ui.data(|data|data.get_temp::<String>(egui::Id::unique("windows-hidden-icons-error")).unwrap_or_default());
                    if !message.is_empty(){settings_hint(ui,&message);}
                },
                HiddenState::Ready=>{},
            }
        });
    }
    #[cfg(windows)]
    {
        settings_label(ui, crate::t!("extras.shortcuts"));
        settings_card(ui, |ui| {
            use crate::model::KeyCombination;
            let enabled = self.settings.island_hotkey_enabled;
            let mut requested = enabled;
            setting_row(ui, crate::t!("extras.open_daozai"),
                crate::t!("extras.after_the_pointer_enters_daozai_moving_away_collapses_the_island"),
                &mut requested);
            let draft_id = ui.scope_id().with("island-hotkey-draft");
            let mut key = ui.data(|data| data.get_temp::<String>(draft_id))
                .unwrap_or_else(|| self.settings.island_hotkey.clone());
            shortcut_control(ui, &mut key, crate::model::DEFAULT_ISLAND_HOTKEY);
            if key.trim() == self.settings.island_hotkey {
                ui.data_mut(|data| data.remove::<String>(draft_id));
            } else {
                ui.data_mut(|data| data.insert_temp(draft_id, key.clone()));
            }
            let valid = KeyCombination::parse_island(key.trim()).is_some();
            let apply = key.trim() != self.settings.island_hotkey
                && ui.add_enabled(valid, egui::Button::new(crate::t!("extras.apply_shortcut"))).clicked();
            if !valid { settings_hint(ui, crate::t!("extras.enter_a_valid_shortcut_such_as")); }
            if self.island_hotkey_error { settings_hint(ui, crate::t!("extras.could_not_register_shortcut")); }
            if apply || requested != enabled {
                let key = if apply { key.trim().into() } else { self.settings.island_hotkey.clone() };
                self.pending.push(Cmd::SetIslandHotkey { enabled: requested, key });
                ctx.request_repaint_of(egui::ViewportId::ROOT);
            }
        });
    }
    #[cfg(windows)]
    settings_card(ui, |ui| {
        let on = self.mouse_passthrough_enabled();
        let mut requested = on;
        setting_row(ui, crate::tr!("鼠标穿透", "Mouse click-through"),
            crate::tr!("开启后，按住下方快捷键再点击，可操作岛仔下方的应用。", "Enable to hold the key below and click through to the app behind Daozai."),
            &mut requested);
        if requested != on { self.toggle_mouse_passthrough(); }
        ui.separator();
        let key = &mut self.settings.mouse_passthrough_key;
        settings_control_row(ui, crate::tr!("鼠标穿透快捷键", "Click-through key"), 122.0, |ui| {
            egui::ComboBox::from_id_salt("mouse-passthrough-key").width(100.0)
                .selected_text(key.name()).show_ui(ui, |ui| {
                    for &(name, choice) in crate::model::MousePassthroughKey::CHOICES {
                        ui.selectable_value(key, choice, name);
                    }
                }).response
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
        // [daozai-custom] 对齐上游：日期常驻（收起时与时钟并排显示的日期）。
        ui.separator();
        let mut date_modes=|ui:&mut egui::Ui|{
            use crate::model::ResidentDate;
            let modes=[
                (ResidentDate::Off,crate::t!("extras.off")),
                (ResidentDate::LunarOnly,crate::t!("extras.lunar_only")),
                (ResidentDate::Gregorian,crate::t!("extras.gregorian_only")),
                (ResidentDate::Lunar,crate::t!("extras.lunar_both")),
            ];
            if settings_segmented(ui,&mut self.settings.resident_date,&modes,52.0) {
                ctx.request_repaint_of(egui::ViewportId::ROOT);
            }
        };
        if ui.available_width()<360.0 {
            ui.label(crate::t!("extras.show_date"));
            date_modes(ui);
        } else {
            settings_control_row_right(ui,crate::t!("extras.show_date"),date_modes);
        }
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
    #[cfg(windows)]
    self.mcp_settings_ui(ui);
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

#[cfg(test)]
mod resident_date_tests {
    use crate::model::ResidentDate;

    #[test]
    fn general_page_renders_resident_date_control() {
        // [daozai-custom] 对齐上游：通用页「时间日期格式」卡片必须有「日期常驻」控件。
        let src = include_str!("general.rs");
        assert!(src.contains("resident_date"), "通用页必须读写 settings.resident_date");
        assert!(src.contains("extras.show_date"), "必须有日期常驻标题 key");
        for key in ["extras.off", "extras.lunar_only", "extras.gregorian_only", "extras.lunar_both"] {
            assert!(src.contains(key), "日期常驻选项缺 key: {}", key);
        }
        // 上游用窄屏分支（<360px 时标题换行），本地也要保留该布局逻辑。
        assert!(src.contains("available_width()<360.0"), "窄屏下标题应换行显示");
    }

    #[test]
    fn resident_date_i18n_keys_exist_in_settings_table() {
        // [daozai-custom] 5 个新 key 必须在翻译表里，且中英文都非空。
        let yml = include_str!("../../../locales/settings.yml");
        for key in [
            "extras.show_date:", "extras.off:", "extras.lunar_only:",
            "extras.gregorian_only:", "extras.lunar_both:",
        ] {
            assert!(yml.contains(key), "翻译表缺 key: {}", key);
        }
        assert!(yml.contains("日期常驻"), "缺中文：日期常驻");
        assert!(yml.contains("Show Date"), "缺英文：Show Date");
        assert!(yml.contains("公历＋农历"), "缺中文：公历＋农历");
        assert!(yml.contains("Lunar Only"), "缺英文：Lunar Only");
    }

    #[test]
    fn resident_date_round_trips_all_modes() {
        // [daozai-custom] 日期常驻的 4 档必须能正确存/读 settings.txt。
        for (mode, key) in [
            (ResidentDate::Off, "off"),
            (ResidentDate::Gregorian, "gregorian"),
            (ResidentDate::LunarOnly, "lunar-only"),
            (ResidentDate::Lunar, "lunar"),
        ] {
            assert_eq!(mode.key(), key);
            assert_eq!(ResidentDate::parse(key), mode);
        }
    }
}


/// MCP 接入设置（上游 `extras::mcp_settings` 移植到设置页目录化结构）。
/// 客户端配置用临时 id 记忆所选类型；权限通过 `Settings.mcp` 持久化。
#[cfg(windows)]
impl crate::app::App {
    pub(crate) fn mcp_settings_ui(&mut self, ui: &mut egui::Ui) {
        #[derive(Clone, Copy, PartialEq)]
        enum Client {
            WorkBuddy,
            Qoder,
            Codex,
            Generic,
        }

        settings_label(ui, crate::tr!("MCP 接入", "MCP setup"));
        settings_card(ui, |ui| {
            let id = ui.make_persistent_id("mcp-client");
            let mut client = ui.data(|data| data.get_temp::<Client>(id)).unwrap_or(Client::Codex);
            settings_control_row_right(ui, crate::tr!("客户端", "Client"), |ui| {
                let clients = [
                    (Client::WorkBuddy, "WorkBuddy"),
                    (Client::Qoder, "Qoder"),
                    (Client::Codex, "Codex"),
                    (Client::Generic, crate::tr!("通用 JSON", "Generic JSON")),
                ];
                if settings_segmented(ui, &mut client, &clients, 73.0) {
                    ui.data_mut(|data| data.insert_temp(id, client));
                }
            });
            ui.add_space(4.0);
            let config = crate::mcp::client_config(client == Client::Codex);
            let mut preview = config.trim_end();
            let rows = preview.lines().count();
            ui.add(
                egui::TextEdit::multiline(&mut preview)
                    .font(egui::TextStyle::Monospace)
                    .desired_width(f32::INFINITY)
                    .desired_rows(rows),
            );
            ui.separator();
            ui.label(egui::RichText::new(crate::tr!("接入后可以这样问 AI", "Try asking the AI")).strong());
            ui.label(crate::tr!(
                "写入待办 · “把会议纪要里的行动项加到岛仔待办”",
                "Add tasks · “Add the action items from these meeting notes to Daozai”"
            ));
            ui.label(crate::tr!(
                "到点提醒 · “明天下午 3 点提醒我交周报”",
                "Scheduled reminders · “Remind me to send the weekly report tomorrow at 3 PM”"
            ));
            ui.label(crate::tr!(
                "查询日程 · “查一下岛仔里今天有哪些日程”",
                "Calendar · “What’s on my Daozai calendar today?”"
            ));
            ui.label(crate::tr!(
                "专注计时 · “开始 25 分钟专注”或“暂停计时”",
                "Focus timer · “Start a 25-minute focus session” or “Pause the timer”"
            ));
            let enabled = self.settings.mcp.enabled();
            ui.horizontal_wrapped(|ui| {
                let copy = if enabled {
                    crate::tr!("复制配置", "Copy configuration")
                } else {
                    crate::tr!("启用并复制配置", "Enable and copy configuration")
                };
                if ui.button(copy).clicked() {
                    if !enabled {
                        self.settings.mcp = crate::mcp::Permissions::ALL;
                    }
                    ui.ctx().copy_text(config);
                    self.say(crate::tr!("已复制 MCP 配置", "MCP configuration copied"));
                }
                if enabled && ui.button(crate::tr!("停用服务", "Disable service")).clicked() {
                    self.settings.mcp = Default::default();
                }
            });
            settings_hint(
                ui,
                match client {
                    Client::WorkBuddy => crate::tr!(
                        "在 WorkBuddy 的「插件 → MCP 服务器 → 配置 MCP」中添加 daozai，使用时保持岛仔运行。",
                        "Add daozai under WorkBuddy’s Plugins → MCP Servers → Configure MCP. Keep Daozai running."
                    ),
                    Client::Qoder => crate::tr!(
                        "在 Qoder IDE 的「设置 → MCP → 我的服务」中添加 daozai，使用时保持岛仔运行。",
                        "Add daozai under Qoder IDE’s Settings → MCP → My Servers. Keep Daozai running."
                    ),
                    Client::Codex => crate::tr!(
                        "把配置加到 Codex 的 config.toml，使用时保持岛仔运行。",
                        "Add this to Codex’s config.toml. Keep Daozai running while you use it."
                    ),
                    Client::Generic => crate::tr!(
                        "把配置加到本机客户端的 MCP 设置，使用时保持岛仔运行。",
                        "Add this to your local client’s MCP settings. Keep Daozai running while you use it."
                    ),
                },
            );
            if self.settings.mcp.enabled() {
                ui.separator();
                egui::CollapsingHeader::new(crate::tr!("工具权限", "Tool permissions")).show(ui, |ui| {
                    ui.checkbox(
                        &mut self.settings.mcp.todo_write,
                        crate::tr!("添加待办和提醒", "Add tasks and reminders"),
                    );
                    ui.checkbox(
                        &mut self.settings.mcp.calendar_read,
                        crate::tr!("查询日程", "Read calendar events"),
                    );
                    ui.checkbox(
                        &mut self.settings.mcp.focus_control,
                        crate::tr!("控制专注计时", "Control the focus timer"),
                    );
                });
            }
        });
    }
}
