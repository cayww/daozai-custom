//! [daozai-custom] 设置页解耦：自定义与集成。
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
    pub(crate) fn tab_custom(&mut self, ui: &mut egui::Ui) {
    // ===== 本地定制的第三方集成：网易云 / 手机 / 浏览器 / MAA =====
    // 上面选分类、下面只显示该分类的配置项（与液态玻璃配置页同一套交互）。
    // 液态玻璃与交互已移到「外观」页（SETTINGS_TAB_APPEARANCE）。
    settings_segmented(ui,&mut self.custom_cfg_tab,&[
        (0u8,crate::t!("custom_page.netease_cloud_music")),(1u8,crate::t!("custom_page.phone")),(2u8,crate::t!("custom_page.browser")),(3u8,"MAA"),(4u8,"AI 会话")
    ],76.0);
    ui.add_space(6.0);
    match self.custom_cfg_tab {
    0 => {
    // ---- 网易云音乐 ----
    settings_label(ui,crate::t!("custom_page.netease_cloud_music"));
    // 精准进度：BetterNCM 加载器 + InfLink-rs 接管 SMTC，让时间线带准确进度。
    // 与下面的调试端口（CDP 跳转/音量）共存，互不替代。
    settings_label(ui,crate::t!("custom_page.precise_progress"));
    settings_card(ui,|ui|{
        let st=crate::media_plugin::status();
        let (color_light,color_dark)=match st.state {
            crate::media_plugin::PluginState::Installed => (Color32::from_rgb(46,125,50),Color32::from_rgb(129,199,132)),
            crate::media_plugin::PluginState::ForeignLoader => (Color32::from_rgb(198,120,30),Color32::from_rgb(240,180,90)),
            _ => (Color32::from_gray(120),Color32::from_gray(160)),
        };
        ui.label(egui::RichText::new(st.state.label()).size(13.0).strong().color(settings_color(ui.ctx(),color_light,color_dark)));
        if !st.version.is_empty() {
            ui.label(egui::RichText::new(format!("网易云 {} · {}",st.version,st.arch)).size(11.5).color(settings_color(ui.ctx(),Color32::from_gray(180),Color32::from_gray(75))));
        }
        if st.running { settings_hint(ui,crate::t!("custom_page.netease_running_hint")); }
        if st.legacy_conflict { settings_hint(ui,crate::t!("custom_page.old_inflink_hint")); }
        if !st.tested && st.supported { settings_hint(ui,crate::t!("custom_page.netease_untested_hint")); }
        settings_hint(ui,crate::t!("custom_page.precise_progress_desc"));
        ui.separator();
        ui.horizontal(|ui|{
            let installed=st.state==crate::media_plugin::PluginState::Installed;
            // LoaderOnly 时只给「启用」补全插件，不显示卸载——
            // 否则两个按钮并存，用户点了卸载反而把加载器删了。
            let can_uninstall=st.state!=crate::media_plugin::PluginState::LoaderOnly
                && (installed || crate::media_plugin::can_uninstall());
            if !installed && ui.button(crate::t!("custom_page.enable_precise_progress")).clicked() {
                match crate::media_plugin::install() {
                    Ok(msg)=>self.say(msg),
                    Err(e)=>self.say(format!("启用失败：{e}")),
                }
            }
            if can_uninstall && ui.button(crate::t!("custom_page.uninstall")).clicked() {
                match crate::media_plugin::uninstall() {
                    Ok(msg)=>self.say(msg),
                    Err(e)=>self.say(format!("卸载失败：{e}")),
                }
            }
            if st.running && ui.button(crate::t!("custom_page.close_netease")).clicked() {
                match crate::media_plugin::close_netease(false) {
                    Ok(())=>self.say(crate::t!("extras.netease_cloud_music_closed")),
                    Err(e)=>self.say(format!("关闭失败：{e}")),
                }
            }
            if installed && !st.running && ui.button(crate::t!("custom_page.start_netease")).clicked() {
                match crate::media_plugin::close_netease(true) {
                    Ok(())=>self.say(crate::t!("extras.netease_cloud_music_started")),
                    Err(e)=>self.say(format!("启动失败：{e}")),
                }
            }
            if ui.button(crate::t!("custom_page.open_plugins_dir")).clicked(){crate::media_plugin::open_plugins_dir();}
        });
    });
    settings_label(ui,crate::t!("custom_page.debug_port_control"));
    settings_card(ui,|ui|{
        let before=self.settings.netease_cdp_control;
        setting_row(ui,crate::t!("extras.enable_cdp"),crate::t!("extras.off_by_default_jump_via_smtc_and_volume_via_desc"),&mut self.settings.netease_cdp_control);
        if before!=self.settings.netease_cdp_control{self.settings.save();}
        ui.separator();
        let fixed=crate::smtc::netease_control::shortcut_fixed();
        ui.label(egui::RichText::new(if fixed{"快捷方式已带调试端口"}else{"快捷方式还没有调试端口"}).size(12.5).strong());
        settings_hint(ui,crate::t!("custom_page.debug_port_desc"));
        ui.separator();
        ui.horizontal(|ui|{
            if ui.button(crate::t!("custom_page.repair_shortcuts")).clicked(){
                let count=crate::smtc::netease_control::fix_all_shortcuts();
                if count==0 {self.say(crate::t!("extras.no_netease_cloud_music_shortcut_to_modify_wa"));}
                else {self.say(format!("已修复 {count} 个快捷方式，重启网易云后生效"));}
            }
            if ui.button(crate::t!("custom_page.revoke_debug_port")).clicked(){
                let count=crate::smtc::netease_control::restore_shortcuts();
                self.say(if count==0{"没有需要撤销的快捷方式".to_owned()}else{format!("已撤销 {count} 条快捷方式的调试端口，重启网易云后生效")});
            }
        });
        ui.horizontal(|ui|{
            ui.label(egui::RichText::new(crate::t!("extras.specify_manually_if_not_found")).size(11.0).color(settings_color(ui.ctx(),Color32::from_gray(180),Color32::from_gray(75))));
            if ui.button(crate::t!("custom_page.choose_file")).clicked(){
                match crate::system::pick_files_for("选择网易云快捷方式",false){
                    Ok(files)=>if let Some(path)=files.first(){
                        match crate::smtc::netease_control::fix_shortcut(path){
                            Ok(message)=>self.say(message),
                            Err(error)=>self.say(error),
                        }
                    }else{self.say(crate::t!("extras.no_file_selected"));},
                    Err(error)=>self.say(format!("打开文件对话框失败：{}",error)),
                }
            }
        });
    });

    }
    1 => {
    // ---- 手机（连接状态 + 手机功能）----
    settings_label(ui,crate::t!("custom_page.phone"));
    settings_hint(ui,crate::t!("custom_page.phone_intro"));
    settings_label(ui,crate::t!("custom_page.connection_status"));
    settings_card(ui,|ui|{
        // 连接状态：直接读手机连接卡片，不经电量开关。
        let (linked, device) = phone_link_snapshot();
        // 手机电量在「无线设备」页展示，此处只显示连接状态与设备名。
        let status_text = if linked {
            if device.is_empty() { crate::t!("bluetooth_ui.connected").to_string() } else { format!("已连接：{device}") }
        } else {
            crate::t!("mail.disconnected").to_string()
        };
        let (light, dark) = if linked {
            (Color32::from_rgb(46,125,50), Color32::from_rgb(129,199,132))
        } else {
            (Color32::from_gray(120), Color32::from_gray(160))
        };
        ui.label(egui::RichText::new(status_text).size(13.0).strong().color(settings_color(ui.ctx(), light, dark)));

        // 一键打开「手机连接」：已装直接启动，未装跳商店。
        let open = if phone_link_installed() {
            Some(("打开手机连接", "explorer.exe", "shell:AppsFolder\\Microsoft.YourPhone_8wekyb3d8bbwe!App"))
        } else {
            Some(("安装手机连接", "explorer.exe", "ms-windows-store://pdp/?ProductId=9NMPJ99VJBWV"))
        };
        if let Some((label, prog, arg)) = open {
            if ui.button(label).clicked() {
                let _ = std::process::Command::new(prog).arg(arg).spawn();
            }
        }
        settings_hint(ui, crate::t!("custom_page.phone_connect_desc"));
    });
    settings_label(ui,crate::t!("custom_page.phone_features"));
    settings_card(ui,|ui|{
        ui.label(egui::RichText::new(crate::t!("extras.phone_notifications_appear_as_regular_notice")).size(12.0).color(settings_color(ui.ctx(),Color32::from_gray(180),Color32::from_gray(75))));
        ui.separator();
        ui.label(egui::RichText::new(crate::t!("custom_page.phone_app_list")).size(12.0).color(settings_color(ui.ctx(),Color32::from_gray(180),Color32::from_gray(75))));
        let before_phone_apps=self.phone_apps.items.clone();
        for (name,label,allow) in &mut self.phone_apps.items {
            let title=if label==name {name.clone()} else {format!("{} · {}",label,name)};
            setting_row(ui,&title,"",allow);
        }
        if before_phone_apps!=self.phone_apps.items{self.phone_apps.save();}
    });
    }
    2 => {
    // ---- 浏览器（安装 + 下载提示 + 工作原理）----
    settings_label(ui,crate::t!("custom_page.browser"));
    settings_label(ui,crate::t!("market_browse_ui.install"));
    settings_card(ui,|ui|{
        { let uictx=ui.ctx().clone(); bridge_card_body(self,&uictx,ui); }
    });
    settings_label(ui,crate::t!("custom_page.download_alerts"));
    settings_card(ui,|ui|{
        let before=self.browser_prefs.clone();
        setting_number(ui,"完成提示时长",&mut self.browser_prefs.done_seconds,3,60,crate::t!("local_ui.sec"),1.0);
        setting_number(ui,crate::t!("custom_page.progress_threshold"),&mut self.browser_prefs.min_progress_mb,0,500," MB",1.0);
        settings_hint(ui,crate::t!("custom_page.progress_threshold_desc"));
        if before!=self.browser_prefs{self.browser_prefs.save();}
    });
    settings_label(ui,crate::t!("custom_page.how_it_works"));
    settings_card(ui,|ui|{
        ui.label(egui::RichText::new(crate::t!("extras.the_browser_extension_sends_download_events")).size(12.0).color(settings_color(ui.ctx(),Color32::from_gray(180),Color32::from_gray(75))));
    });
    }
    3 => {
    // ---- MAA（状态 + 上岛提醒 + 路径）----
    settings_label(ui,"MAA");
    // 对接前提：通知名单里开启 MAA，本页配置才可操作（与状态跟随同步）。
    let maa_on=self.maa_enabled();
    let maa_exe=self.notification_apps.items.iter()
        .find(|(id,name,_)| name=="MAA" || id.to_ascii_lowercase().ends_with("maa.exe"))
        .map(|(id,_,_)| id.clone());
    let log_path=self.maa_log_path();
    let log_ready=log_path.as_ref().is_some_and(|p|p.is_file());

    settings_label(ui,crate::t!("custom_page.status"));
    settings_card(ui,|ui|{
        let (text,light,dark)=if !maa_on {
            ("未对接：勾选通知里的 MAA，或在下方指定 MAA 程序".to_string(),Color32::from_gray(120),Color32::from_gray(160))
        } else if log_ready {
            ("已对接：正在跟随 MAA 日志".to_string(),Color32::from_rgb(46,125,50),Color32::from_rgb(129,199,132))
        } else {
            ("已开启通知，但没找到 MAA 日志".to_string(),Color32::from_rgb(198,120,30),Color32::from_rgb(240,180,90))
        };
        ui.label(egui::RichText::new(text).size(13.0).strong().color(settings_color(ui.ctx(),light,dark)));
        if let Some(exe)=maa_exe.as_ref() {
            ui.label(egui::RichText::new(format!("MAA：{exe}")).size(11.5).color(settings_color(ui.ctx(),Color32::from_gray(180),Color32::from_gray(75))));
        }
        if let Some(path)=log_path.as_ref() {
            ui.label(egui::RichText::new(format!("日志：{}",path.display())).size(11.5).color(settings_color(ui.ctx(),Color32::from_gray(180),Color32::from_gray(75))));
        }
        if !maa_on {
            settings_hint(ui,crate::t!("custom_page.maa_tip"));
        } else if !log_ready {
            settings_hint(ui,crate::t!("custom_page.maa_log_missing"));
        }
    });

    settings_label(ui,crate::t!("custom_page.island_alert"));
    settings_card(ui,|ui|{
        ui.add_enabled_ui(maa_on,|ui|{
            let before=self.maa.prefs.clone();
            setting_row(ui,crate::t!("extras.persistent_progress"),crate::t!("extras.pinned_at_runtime_fills_up_as_tasks_complete_desc"),&mut self.maa.prefs.resident_progress);
            ui.separator();
            setting_row(ui,crate::t!("extras.task_progress"),crate::t!("extras.disable_the_separate_notice_when_pinned_desc"),&mut self.maa.prefs.notify_chain);
            ui.separator();
            setting_row(ui,crate::t!("extras.recruit_high_rarity"),crate::t!("extras.notify_when_auto_recruit_rolls_a_4_star_or_h_desc"),&mut self.maa.prefs.notify_recruit_star);
            ui.separator();
            setting_row(ui,crate::t!("extras.task_error"),crate::t!("extras.notify_when_a_task_fails_or_is_interrupted_desc"),&mut self.maa.prefs.notify_error);
            ui.separator();
            setting_number(ui,"提示停留",&mut self.maa.prefs.seconds,4,30,crate::t!("local_ui.sec"),1.0);
            settings_hint(ui,crate::t!("custom_page.task_alert_desc"));
            if before!=self.maa.prefs{self.maa.prefs.save();}
        });
    });

    settings_label(ui,crate::t!("custom_page.path"));
    settings_card(ui,|ui|{
        // 这里不能用 maa_on 禁用：没对接时正是要靠它选程序来启用。
        {
            let before=self.maa.prefs.clone();
            settings_control_row(ui,crate::t!("custom_page.maa_program"),80.0,|ui|{
                ui.horizontal(|ui|{
                    let field=(ui.available_width()-70.0).max(90.0);
                    ui.add_sized([field,24.0],egui::TextEdit::singleline(&mut self.maa.prefs.exe_path)
                        .align(egui::Align2::LEFT_CENTER).hint_text("留空自动识别（MAA.exe）"));
                    if ui.button(crate::t!("custom_page.choose")).clicked(){self.pending.push(Cmd::PickMaaExe);}
                }).response
            });
            settings_hint(ui,crate::t!("custom_page.maa_empty_hint"));
            ui.separator();
            settings_control_row(ui,crate::t!("custom_page.log_dir"),80.0,|ui|{
                ui.horizontal(|ui|{
                    let field=(ui.available_width()-70.0).max(90.0);
                    ui.add_sized([field,24.0],egui::TextEdit::singleline(&mut self.maa.prefs.log_dir)
                        .align(egui::Align2::LEFT_CENTER).hint_text("留空自动识别（<MAA目录>\\debug）"));
                    if ui.button(crate::t!("custom_page.choose")).clicked(){self.pending.push(Cmd::PickMaaLogDir);}
                }).response
            });
            settings_hint(ui,crate::t!("custom_page.log_dir_empty_hint"));
            if before!=self.maa.prefs{self.maa.prefs.save();}
        }
    });
    }
    4 => {
    // ---- AI 会话（Claude Code / Codex）----
    settings_label(ui,crate::t!("custom_page.ai_sessions"));
    settings_card(ui,|ui|{
        let before=self.settings.agent_hooks_enabled;
        setting_row(ui,crate::t!("extras.enable_agent_hooks"),crate::t!("extras.install_a_hook_into_claude_code_codex_config_desc"),&mut self.settings.agent_hooks_enabled);
        if before!=self.settings.agent_hooks_enabled{self.settings.save();}
        ui.separator();
        if ui.button(crate::t!("custom_page.install_hooks")).clicked(){
            match crate::agent_approval::start() {
                Ok(_)=>{
                    let (port,token)=crate::agent_approval::credentials();
                    let mut done=Vec::new();
                    match crate::agent_session::install_claude_hooks(port,&token){Ok(())=>done.push("Claude Code"),Err(e)=>self.say(format!("Claude hook 失败：{e}"))}
                    match crate::agent_session::install_codex_hooks(){Ok(())=>done.push("Codex"),Err(e)=>self.say(format!("Codex hook 失败：{e}"))}
                    match crate::agent_session::install_workbuddy_hooks(port,&token){Ok(())=>done.push("WorkBuddy"),Err(e)=>self.say(format!("WorkBuddy hook 失败：{e}"))}
                    if !done.is_empty(){self.say(format!("已安装 {} hooks，审批服务端口 {port}",done.join(" / ")));}
                }
                Err(e)=>self.say(format!("审批服务启动失败：{e}")),
            }
        }
        if ui.button(crate::t!("custom_page.uninstall_hooks")).clicked(){
            let mut n=0;
            match crate::agent_session::uninstall_claude_hooks(){Ok(c)=>n+=c,Err(e)=>self.say(format!("Claude 卸载失败：{e}"))}
            match crate::agent_session::uninstall_codex_hooks(){Ok(c)=>n+=c,Err(e)=>self.say(format!("Codex 卸载失败：{e}"))}
            match crate::agent_session::uninstall_workbuddy_hooks(){Ok(c)=>n+=c,Err(e)=>self.say(format!("WorkBuddy 卸载失败：{e}"))}
            self.say(format!("已清理 {n} 处 hooks"));
        }
        ui.separator();
        settings_hint(ui,crate::t!("custom_page.hooks_desc"));
    });
    settings_label(ui,crate::t!("custom_page.session_status"));
    settings_card(ui,|ui|{
        let statuses=crate::agent_session::read_statuses();
        if statuses.is_empty(){ui.label(crate::t!("extras.no_sessions"));}
        for st in statuses{
            ui.horizontal(|ui|{
                ui.label(egui::RichText::new(match st.provider{"claudeCode"=>"Claude Code",_=>"Codex"}).size(12.5).strong());
                ui.label(egui::RichText::new(st.phase.label()).size(12.0));
                if st.waiting {ui.label(egui::RichText::new(crate::t!("extras.awaiting_approval")).size(11.5).color(Color32::from_rgb(200,140,40)));}
            });
        }
        ui.separator();
        settings_hint(ui,crate::t!("custom_page.readonly_tools"));
        for st in crate::agent_readonly::statuses(){
            ui.horizontal(|ui|{
                ui.label(egui::RichText::new(st.agent.label()).size(12.0).strong());
                let text=if st.active>0{format!("{} 个会话运行中",st.active)}else{crate::t!("performance_ui.free").to_owned()};
                ui.label(egui::RichText::new(text).size(11.5).color(if st.active>0{Color32::from_rgb(46,125,50)}else{Color32::from_gray(130)}));
            });
            if !st.title.is_empty(){ui.label(egui::RichText::new(st.title).size(11.0).color(settings_color(ui.ctx(),Color32::from_gray(180),Color32::from_gray(75))));}
        }
    });
    settings_label(ui,crate::t!("custom_page.pending_approval"));
    settings_card(ui,|ui|{
        let pending=crate::agent_approval::service().map(|s|s.pending()).unwrap_or_default();
        if pending.is_empty(){ui.label(crate::t!("extras.no_pending_approval_requests"));}
        else {
            let mut selected=self.approval_detail_selected.min(pending.len()-1);
            ui.columns(2,|cols|{
                // 左栏：待处理列表（BrimDeck NoticeColumns 思路）
                cols[0].label(egui::RichText::new(crate::t!("appr.pending")).size(12.0).strong());
                for (i,req) in pending.iter().enumerate(){
                    let agent=match req.agent{
                        crate::agent_approval::Agent::ClaudeCode=>"Claude Code",
                        crate::agent_approval::Agent::Codex=>"Codex",
                        crate::agent_approval::Agent::WorkBuddy=>"WorkBuddy",
                    };
                    if cols[0].selectable_label(i==selected,format!("{agent} · {}",req.tool_name)).clicked(){selected=i;}
                    cols[0].label(egui::RichText::new(&req.summary).size(11.0).color(settings_color(cols[0].ctx(),Color32::from_gray(180),Color32::from_gray(75))));
                }
                // 右栏：当前请求详情与动作，主按钮靠右。
                cols[1].separator();
                let req=&pending[selected];
                cols[1].label(egui::RichText::new(&req.title).size(12.5).strong());
                cols[1].label(egui::RichText::new(&req.code).size(11.5).color(settings_color(cols[1].ctx(),Color32::from_gray(200),Color32::from_gray(90))));
                cols[1].horizontal(|ui|{
                    if ui.button(crate::t!("custom_page.deny")).clicked(){
                        crate::agent_approval::service().map(|s|s.decide(req.id,crate::agent_approval::Decision::Deny));
                    }
                    ui.collapsing(crate::t!("appr.more"),|ui|{
                        for (i,suggestion) in req.suggestions.iter().enumerate(){
                            if ui.button(&suggestion.label).clicked(){
                                crate::agent_approval::service().map(|s|s.decide(req.id,crate::agent_approval::Decision::Always(i)));
                            }
                        }
                        if ui.button(crate::t!("custom_page.handle_in_terminal")).clicked(){
                            crate::agent_approval::service().map(|s|s.decide(req.id,crate::agent_approval::Decision::Terminal));
                        }
                    });
                    if ui.button(crate::t!("custom_page.allow")).clicked(){
                        crate::agent_approval::service().map(|s|s.decide(req.id,crate::agent_approval::Decision::Allow));
                    }
                });
            });
            self.approval_detail_selected=selected;
        }
    });
    }
    _ => {}
    }
    }
}
