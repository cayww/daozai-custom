//! App 的 alerts 相关方法。
use super::*;

impl App {
    pub fn notification_title(title:&str)->&str {
        match title {
            "系统音量"=>crate::t!("extras.volume"),
            "大写锁定"=>crate::t!("extras.caps_lock"),
            "键盘输入语言"=>crate::t!("extras.input_language"),
            "网络连接"=>crate::t!("extras.network_2"),
            "电源已连接"=>crate::t!("extras.power_connected"),
            "已切换电池供电"=>crate::t!("extras.on_battery"),
            "蓝牙设备"=>crate::t!("extras.bluetooth_device"),
            "电量偏低"=>crate::t!("extras.low_battery"),
            "岛仔已暂停音乐功能"=>crate::t!("extras.daozai_paused_music_controls"),
            "专注计时"=>crate::t!("extras.focus_timer"),
            "喝水时间到了"=>crate::t!("extras.time_to_hydrate"),
            crate::app::SIT_TITLE=>crate::t!("extras.time_to_stand_up"),
            "今日饮水目标达成"=>crate::t!("extras.hydration_goal_reached"),
            "待办到时间了"=>crate::t!("extras.task_due"),
            "新邮件"=>crate::t!("extras.new_email"),
            "会议提醒"=>crate::t!("extras.meeting_reminder"),
            "材质加载失败"=>crate::t!("extras.couldn_t_load_material"),
            _=>title,
        }
    }
    pub fn alert(
        &mut self,
        title: impl Into<String>,
        body: impl Into<String>,
        page: usize,
        system: bool,
    ) {
        let title = title.into();
        if let Some(kind) = HealthReminder::ALL
            .into_iter()
            .find(|kind| title == kind.title())
        {
            if self.health_pending[kind as usize] {
                return;
            }
            self.health_pending[kind as usize] = true;
            crate::model::save_health_pending(self.health_pending);
        }
        if title == "键盘输入语言" && !self.settings.input_language_hud {
            return;
        }
        let transient = matches!(
            title.as_str(),
            "系统音量"
                | "大写锁定"
                | "键盘输入语言"
                | "网络连接"
                | "电源已连接"
                | "已切换电池供电"
                | "蓝牙设备"
        );
        let a = Alert {
            source: AlertSource::Internal,
            title,
            body: body.into(),
            page,
            at: self.t,
            duration: if transient { 2.5 } else { 8.0 },
            bluetooth: None,
            meeting: None,
            status: None,
            unread: None,
        };
        self.enqueue_alert(a, system);
    }
    pub(crate) fn new_mail_alert(&mut self, body: String) {
        self.alert("新邮件", body, crate::app::MAIL_PAGE, false);
        self.bell.at = self.t;
        self.bell.until = self.t + 6.0;
    }
    /// 浏览器避让时的大字验证码横幅：直接从邮件数据取码，通知和历史都不留明文。
    pub(crate) fn mail_code_alert(&mut self, account: String, uid: u32, body: String) {
        self.enqueue_alert(Alert {
            source: AlertSource::MailCode(account,uid),
            title: "新邮件".into(),
            body,
            page: crate::app::MAIL_PAGE,
            at: self.t,
            duration: 8.0,
            bluetooth: None,
            meeting: None,
            status: None,
            unread: None,
        }, false);
    }
    pub(crate) fn meeting_alert(
        &mut self,
        meeting: crate::mail::Meeting,
        source: String,
        page: usize,
    ) {
        self.enqueue_alert(
            Alert {
                source: AlertSource::Internal,
                title: "会议提醒".into(),
                body: format!("{} · {} · {}", meeting.title, meeting.at, source),
                page,
                at: self.t,
                duration: 12.0,
                bluetooth: None,
                meeting: Some((meeting, source)),
                status: None,
                unread: None,
            },
            true,
        );
    }
    pub(crate) fn bluetooth_alert(&mut self, device: &crate::bt::Device, connected: bool) {
        if !self.settings.bluetooth_notifications {
            return;
        }
        if connected
            && matches!(
                device.kind,
                crate::bt::DeviceKind::Bone
                    | crate::bt::DeviceKind::Earbuds
                    | crate::bt::DeviceKind::Headphones
                    | crate::bt::DeviceKind::Speaker
            )
        {
            self.alerts.retain(|a| a.title != "系统音量");
            if self.notice.as_ref().is_some_and(|a| a.title == "系统音量") {
                self.notice = None;
            }
        }
        let a = Alert {
            source: AlertSource::Internal,
            title: "蓝牙设备".into(),
            body: if connected {
                device.summary()
            } else {
                format!("{} · 已断开", device.name)
            },
            page: 5,
            at: self.t,
            duration: 2.5,
            bluetooth: Some((device.kind, connected)),
            meeting: None,
            status: None,
            unread: None,
        };
        self.enqueue_alert(a, false);
    }
    pub(crate) fn enqueue_alert(&mut self, a: Alert, system: bool) {
        // 通知仅保存在本次运行的内存中。
        if matches!(a.source, AlertSource::Internal | AlertSource::MailCode(..))
        {
            self.history.push_front(Alert { source: AlertSource::Internal, ..a.clone() });
        }
        self.history.truncate(50);
        if self.fullscreen_hidden && a.health().is_some() {
            return;
        }
        // 落盘一份历史：岛仔重启或当时没看到时，还能在设置里回查。
        let status_bus =
            matches!(&a.source,AlertSource::External(id) if id.starts_with("island-status"));
        if !status_bus {
            notice_history_append(&a.title, &a.body);
        }
        // 勿扰：只记账、不打扰。横幅、铃铛、系统通知都不出现，验证码例外（用户要的就是那串数字）。
        if self.muted() && a.status.is_none() && crate::otp::extract("", &a.body, &[]).is_none() {
            return;
        }
        if self.settings.notifications {
            if system && a.source == AlertSource::Internal && self.settings.system_notify {
                let sound = if !self.settings.sound {
                    NotificationSound::Silent
                } else if a.health().is_some() {
                    NotificationSound::Health
                } else {
                    NotificationSound::System
                };
                self.pending
                    .push(Cmd::Notify(a.title.clone(), a.body.clone(), sound));
            }
            let same_event = |old: &Alert| match (&a.meeting, &old.meeting) {
                (Some((next, _)), Some((previous, _))) => {
                    crate::calendar::dedupe_key(next) == crate::calendar::dedupe_key(previous)
                }
                // 状态总线按 key 覆写：内容变了替换，不变也替换以续期，不排队。
                _ if matches!(&a.source,AlertSource::External(id) if id.starts_with("island-status:")) => {
                    old.source == a.source
                }
                // 手机验证码卡片按来源聚合：新验证码直接替换旧卡，不排队刷屏。
                _ if a.title == "验证码" && old.title == "验证码" => {
                    old.source == a.source
                }
                // HUD 瞬时状态（输入语言/大写锁定/音量/网络/电源/蓝牙）共用同一个通知槽：
                // 新状态直接替换旧状态，不排队。否则从「大写锁定」切到「输入语言」时
                // 只能等旧通知 2.5s 过期才显示，快速切换会一直显示上一次的状态。
                _ if a.is_hud() && old.is_hud() => true,
                _ => {
                    old.source == a.source
                        && old.title == a.title
                        && old.unread == a.unread
                        && (a.is_hud() || old.body == a.body)
                }
            };
            if a.source != AlertSource::Internal || a.title != "蓝牙设备" {
                self.alerts.retain(|old| !same_event(old));
            }
            if (a.source != AlertSource::Internal || a.title != "蓝牙设备")
                && self.notice.as_ref().is_some_and(same_event)
            {
                self.notice = Some(a);
                return;
            }
            self.alerts.push_back(a);
            while self.alerts.len() > 8 {
                self.alerts.pop_front();
            }
        }
    }
    pub(super) fn clear_account_notices(&mut self, source: crate::app::Messenger, pid: u32) {
        let matches = |notice: &Alert| {
            notice
                .unread
                .is_some_and(|u| u.source == source && u.pid == pid)
        };
        self.alerts.retain(|notice| !matches(notice));
        if self.notice.as_ref().is_some_and(matches) {
            self.notice = None;
            self.bell.until = 0.0;
        }
    }
    pub(super) fn clear_messenger_notices(&mut self, source: crate::app::Messenger) {
        self.alerts.retain(|a| a.messenger() != Some(source));
        if self
            .notice
            .as_ref()
            .is_some_and(|a| a.messenger() == Some(source))
        {
            self.notice = None;
            self.bell.until = 0.0;
        }
    }
    /// 通用状态总线：外部脚本写 island_status.json 后转成岛上提示。
    /// 来源 id 带上状态 key，同 key 每 2 秒覆写一次，既刷新内容又续期。
    pub(crate) fn push_status(&mut self, s: crate::island_status::Status) {
        let duration = if s.seconds > 0.0 { s.seconds } else { 8.0 };
        let key = s.key();
        self.enqueue_alert(
            Alert {
                source: AlertSource::External(format!("island-status:{key}")),
                title: s.text.clone(),
                body: s.detail.clone(),
                page: usize::MAX,
                at: self.t,
                duration,
                bluetooth: None,
                meeting: None,
                status: Some(s),
                unread: None,
            },
            false,
        );
    }
    /// 状态从 JSON 里删掉：立刻撤下对应提示，不等 8 秒自然过期。
    pub(crate) fn drop_status(&mut self, key: &str) {
        let source = AlertSource::External(format!("island-status:{key}"));
        self.alerts.retain(|a| a.source != source);
        if self.notice.as_ref().is_some_and(|a| a.source == source) {
            self.notice = None;
            self.bell.until = 0.0;
        }
        if self.hud_notice.as_ref().is_some_and(|a| a.source == source) {
            self.hud_notice = None;
        }
    }
    /// 勿扰是否生效（按 app 时间比较，重启后自动失效）。
    pub(crate) fn muted(&self) -> bool {
        self.meeting.quiet_until > self.t
    }
    /// 文本是否命中通知关键词表（大小写不敏感）。
    pub(crate) fn keyword_hit(&self, text: &str) -> bool {
        if text.is_empty() {
            return false;
        }
        // 规则里的 highlight 与关键词表同权：命中就亮琥珀色竖条。
        if self.meeting.notice_rules.hits(text, "highlight") {
            return true;
        }
        let lower = text.to_lowercase();
        // tick 里维护好的小写词表；源字符串刚改、缓存还没跟上时退回现算。
        if self.keyword_src == self.settings.notice_keywords {
            return self
                .keywords
                .iter()
                .any(|word| lower.contains(word.as_str()));
        }
        self.settings
            .keywords()
            .iter()
            .any(|word| lower.contains(&word.to_lowercase()))
    }
    /// 会议自动勿扰：日程刚开始（90 秒内）且还没结束时把勿扰开到会议结束，最多 2 小时。
    /// 同一场会议只触发一次，散会自动失效。
    pub(crate) fn meeting_quiet(&mut self, env: &crate::app::Env) {
        if !self.settings.quiet_meeting || self.muted() {
            return;
        }
        let Ok(day) = chrono::NaiveDate::parse_from_str(&env.today, "%Y-%m-%d") else {
            return;
        };
        let now = chrono::Local::now().timestamp();
        // 缓存今日会议候选，60 秒或跨天才重算，避免高频合并排序引起抖动；
        // 触发窗口是 90 秒，不会因此漏掉会议。
        if self.meeting.meeting_plan.0 != env.today || self.t - self.meeting.meeting_plan.1 > 60.0 {
            let entries = self.calendar_entries(day);
            let plan = meeting_candidates(entries.iter().map(|entry| entry.event));
            self.meeting.meeting_plan = (env.today.clone(), self.t, plan);
        }
        let Some((until, key)) = meeting_hit(&self.meeting.meeting_plan.2, now) else {
            return;
        };
        if self.meeting.quiet_meeting_key.as_deref() == Some(key.as_str()) {
            return;
        }
        self.meeting.quiet_meeting_key = Some(key);
        self.meeting.quiet_until = until as f64;
        self.say(crate::t!("extras.meeting_started_do_not_disturb_until_it_ends"));
    }
    /// AI 额度阈值：任一窗口剩余 ≤ 阈值时提醒一次；回到阈值以上后重新武装。
    /// 每 30 秒看一次内存里的快照，不额外请求接口。
    pub(crate) fn quota_threshold_alert(&mut self) {
        let threshold = self.settings.quota_alert;
        if threshold == 0 {
            return;
        }
        let mut fresh: Vec<(String, f32)> = Vec::new();
        let mut armed = std::collections::HashSet::new();
        for (id, row) in self.quota.rows.iter() {
            let Ok(snapshot) = row else { continue };
            for window in snapshot.windows.iter().chain(snapshot.extra.iter()) {
                if window.remaining <= threshold as f32 {
                    let key = (id.clone(), window.label.clone());
                    if !self.quota_alerted.contains(&key) {
                        fresh.push((window.label.clone(), window.remaining));
                    }
                    armed.insert(key);
                }
            }
        }
        self.quota_alerted = armed;
        for (label, remaining) in fresh {
            self.alert("AI 额度", format!("{label} 只剩 {remaining:.0}%"), 7, true);
        }
    }
    /// 把一条历史通知重新弹出来（「稍后提醒」用）。
    pub(crate) fn replay_notice(&mut self, title: String, body: String) {
        self.enqueue_alert(
            Alert {
                source: AlertSource::External("notice-history".into()),
                title,
                body,
                page: usize::MAX,
                at: self.t,
                duration: if cfg!(test) { 4.5 } else { 30.0 },
                bluetooth: None,
                meeting: None,
                status: None,
                unread: None,
            },
            false,
        );
    }
    /// 稍后提醒：`minutes` 分钟后再弹一次。
    #[cfg_attr(not(test), allow(dead_code))] // 由测试覆盖，production 未接线时保留
    pub(crate) fn snooze_notice(&mut self, minutes: f64, title: String, body: String) {
        self.bell.snoozed.push((self.t + minutes * 60.0, title, body));
        self.say(format!("{minutes:.0} 分钟后再提醒"));
    }
    /// 到点的「稍后提醒」重新入队，一次只处理一条，避免同一帧连弹。
    pub(crate) fn tick_snoozed(&mut self) {
        if let Some(index) = self.bell.snoozed.iter().position(|(due, _, _)| self.t >= *due) {
            let (_, title, body) = self.bell.snoozed.remove(index);
            self.replay_notice(title, body);
        }
    }
    /// 勿扰开关：`minutes = 0` 关闭。只在本次运行内有效，重启后恢复关闭。
    pub(crate) fn set_quiet(&mut self, minutes: u32) {
        self.settings.quiet_minutes = minutes;
        self.settings.save();
        self.meeting.quiet_until = if minutes == 0 {
            0.0
        } else {
            self.t + minutes as f64 * 60.0
        };
        self.say(if minutes == 0 {
            "勿扰已关闭".to_string()
        } else {
            format!("勿扰 {minutes} 分钟")
        });
    }
    /// 这条通知是否进入处理流程。手机连接的通知走普通通知通道，不再有独立的
    /// 「短信与来电」开关；其它应用只看监听范围（全部应用 / 仅 QQ）。
    pub(crate) fn accepts_notification(&self, id: &str, phone: bool) -> bool {
        if !self.settings.read_notifications || id.is_empty() {
            return false;
        }
        if phone {
            return true;
        }
        !self.settings.qq_only || id == "QQ"
    }
    pub fn receive_notification(&mut self, app: String, id: String, body: String) {
        if crate::system::phone_channel(&id) {
            self.notify_phone(app, id, body);
            return;
        }
        self.receive_notification_from(app, id, body, None);
    }
    pub fn receive_notification_from(
        &mut self,
        app: String,
        id: String,
        body: String,
        unread: Option<crate::app::Unread>,
    ) {
        // 手机连接的通知本身走普通通知通道，不再单独转发所有短信和来电；
        // 只有识别到验证码时，才交给 notify_phone 走独立的验证码卡片。
        let phone = crate::system::phone_channel(&id);
        if phone {
            self.maybe_register_phone_app(&id, &body);
            if !crate::system::phone_app(&body, &self.phone_apps)
                .map(|(_, allow)| allow)
                .unwrap_or(true)
            {
                return;
            }
            if unread.is_none() && crate::otp::extract("", &body, &[]).is_some() {
                self.notify_phone(app, id, body);
                return;
            }
        }
        if !self.settings.read_notifications
            || id.is_empty()
            || (!phone && !crate::messenger::NotificationFilter::for_settings(&self.settings).allows(&id))
        {
            return;
        }
        if crate::messenger::suppresses_toast(
            &app,
            &id,
            crate::messenger::toast_suppression(&self.settings),
        ) {
            return;
        }
        let client = crate::app::Messenger::from_notification_id(&id)
            .filter(|client| client.adapter().capture == crate::messenger::Capture::SystemToast);
        let id = client
            .map(|client| client.adapter().notification_id.to_string())
            .unwrap_or(id);
        // 岛仔自己发出的系统提醒会被通知中心回传；已在历史里的同一内容不再入队，避免重复显示。
        if crate::messenger::Messenger::from_notification_id(&id).is_none()
            && self
                .history
                .iter()
                .any(|a| format!("{} · {}", a.title, a.body) == body
                    || crate::locale::is_english()
                        && format!("{} · {}", a.display_title(), a.display_body()) == body)
        {
            return;
        }
        if !self.notification_apps.observe(&id, &app) || !self.settings.notifications {
            return;
        }
        let unread = client.map(|client| {
            unread
                .filter(|u| u.source == client && u.pid != 0)
                .unwrap_or(crate::app::Unread::of(client))
        });
        if let Some(unread) = unread {
            self.mark_messenger(unread.source, unread.pid, unread.window);
        }
        self.bell.at = self.t;
        self.bell.until = self.t + 4.5;
        let title = app.chars().filter(|c| !c.is_control()).take(80).collect();
        let body = if self.settings.notification_preview {
            let mut text = body
                .chars()
                .filter(|c| !c.is_control())
                .take(300)
                .collect::<String>();
            if let Some(code) = crate::otp::extract("", &text, &[]) {
                text = crate::mail_privacy::mask(&text, &code.text);
            }
            text
        } else {
            crate::t!("extras.new_notification_preview_hidden").into()
        };
        self.enqueue_alert(
            Alert {
                source: AlertSource::External(id),
                title,
                body,
                page: usize::MAX,
                at: self.t,
                duration: 4.5,
                bluetooth: None,
                meeting: None,
                unread,
                status: None,
            },
            false,
        );
    }
    pub fn reveal_messenger_notice(&mut self, unread: crate::app::Unread) {
        if !unread.source.adapter().dismiss_unread || !self.pending_messengers.contains(&unread) {
            return;
        }
        let body = if unread.pid == 0 {
            crate::t!("extras.couldn_t_identify_the_account")
        } else {
            crate::t!("extras.couldn_t_open_the_window")
        };
        let source = if unread.source.adapter().capture == crate::messenger::Capture::Taskbar {
            AlertSource::Messenger(unread.source)
        } else {
            AlertSource::External(unread.source.adapter().notification_id.into())
        };
        self.notice = Some(Alert {
            source,
            title: unread.source.name().into(),
            body: body.into(),
            page: usize::MAX,
            at: self.t,
            duration: 4.5,
            bluetooth: None,
            meeting: None,
            unread: Some(unread),
            status: None,
        });
        self.bell.at = self.t;
        self.bell.until = self.t + 4.5;
    }
    pub(crate) fn tick_alerts(&mut self) {
        self.pending_messengers.retain(|u| {
            u.source.enabled(&self.settings)
                && (u.source.adapter().capture != crate::messenger::Capture::SystemToast
                    || self
                        .notification_apps
                        .items
                        .iter()
                        .any(|(key, _, on)| key == u.source.adapter().notification_id && *on))
        });
        let allowed = |a: &Alert| match &a.source {
            AlertSource::Internal => !self.fullscreen_hidden || a.health().is_none(),
            AlertSource::MailCode(..) => !self.fullscreen_hidden,
            AlertSource::Messenger(client) => client.enabled(&self.settings),
            #[cfg(windows)]
            AlertSource::Plugin { .. } => true,
            AlertSource::External(id) => {
                // 手机通道与状态总线不走应用名单：手机看通知总开关，状态总线常放行。
                let phone = crate::system::phone_channel(id);
                let status_bus = id == "island-status" || id.starts_with("island-status:");
                if status_bus {
                    return self.settings.notifications;
                }
                if phone {
                    return self.settings.notifications && self.settings.read_notifications;
                }
                self.settings.read_notifications
                    && crate::messenger::NotificationFilter::for_settings(&self.settings).allows(id)
                    && self.settings.notifications
                    && !crate::messenger::suppresses_toast(
                        &a.title,
                        id,
                        crate::messenger::toast_suppression(&self.settings),
                    )
                    && self
                        .notification_apps
                        .items
                        .iter()
                        .any(|(key, _, on)| key == id && *on)
            }
        };
        self.alerts.retain(&allowed);
        if self.notice.as_ref().is_some_and(|a| !allowed(a)) {
            self.notice = None;
        }
        if self.hud_notice.as_ref().is_some_and(|a| !allowed(a)) {
            self.hud_notice = None;
        }
        if self.fullscreen_hidden {
            self.pending.retain(|cmd|!matches!(cmd,Cmd::Notify(title,..)if HealthReminder::ALL.into_iter().any(|kind|title==kind.title())));
        }
        if !self.settings.notification_preview {
            for a in self
                .alerts
                .iter_mut()
                .chain(self.notice.iter_mut())
                .chain(self.hud_notice.iter_mut())
            {
                let keep = matches!(&a.source,AlertSource::External(id) if crate::system::phone_channel(id) || id=="island-status" || id.starts_with("island-status:"));
                if !keep && matches!(&a.source, AlertSource::External(_)) {
                    a.body = crate::t!("extras.new_notification_preview_hidden").into();
                }
            }
        }
        if self
            .notice
            .as_ref()
            .is_some_and(|a| self.t - a.at > a.duration)
        {
            self.notice = None;
        }
        if self.notice.is_none() {
            if let Some(mut a) = self.alerts.pop_front() {
                a.at = self.t;
                self.notice = Some(a);
            }
        }
    }
    pub(crate) fn draw_notice(&mut self, c: &Card, panel: Rect, a: &Alert, _cmds: &mut Vec<Cmd>) {
        let nc = c.clipped(0.0, 0.0, panel.width(), panel.height());
        if let AlertSource::MailCode(account,uid)=&a.source {
            if let Some(item)=self.mail.alert_code_item(account,*uid,self.t,self.settings.mail_code_hide_seconds) {
                let code=item.code.as_deref().unwrap_or_default();
                let width=nc.text_w(code,27.0,W::Bold);
                let size=27.0*(126.0/width).min(1.0);
                crate::paint::bell(&nc,22.0,30.0,theme::GRAY,0.0);
                nc.centered_text(135.0,16.0,&nc.fit(&item.from,11.0,W::Regular,126.0),11.0,W::Regular,theme::GRAY,H::Center);
                nc.centered_text(135.0,39.0,code,size,W::Bold,theme::GREEN,H::Center);
                let copy_id=format!("mail-code-copy:{account}:{uid}");
                if notice_button(&nc,204.0,20.0,52.0,crate::t!("extras.copy"),&copy_id) {
                    let code=code.to_owned();
                    self.notice=None;
                    self.code_copied(&code);
                    _cmds.push(Cmd::Copy(code));
                }
            }
            return;
        }
        // 上游 v0.6.70：插件通知走自己的横幅绘制（打开会话/看详情/关闭）。
        #[cfg(windows)]
        if let AlertSource::Plugin { source, id } = &a.source {
            self.draw_plugin_notice_banner(&nc, a, source, id, _cmds);
            return;
        }
        // 关键词高亮：命中词表时在卡片最左侧亮一条琥珀色竖条。
        // 只加一条竖条，不动文字和任何控件的位置，布局与测试友好的部分保持原样。
        if a.status.is_none() && (self.keyword_hit(&a.title) || self.keyword_hit(&a.body)) {
            nc.fill(2.5, 10.0, 2.5, 24.0, 1.25, Color32::from_rgb(239, 159, 39));
        }
        if let Some(source) = a.messenger() {
            messenger_icon(&nc, 22.0, 22.0, source);
            nc.circle(31.0, 14.0, 2.6, Color32::from_rgb(255, 72, 72));
            nc.centered_text(
                44.0,
                14.0,
                &a.title,
                11.0,
                W::Semibold,
                theme::WHITE,
                H::Left,
            );
            nc.centered_text(
                44.0,
                30.0,
                &nc.fit(&a.body, 10.5, W::Regular, 154.0),
                10.5,
                W::Regular,
                theme::GRAY,
                H::Left,
            );
            if notice_button(&nc, 206.0, 12.0, 52.0, "查看", "messenger-view") {
                _cmds.push(Cmd::ViewMessenger(
                    a.unread.unwrap_or_else(|| self.latest_unread(source)),
                ));
            }
            if notice_button(&nc, 265.0, 12.0, 52.0, "关闭", "messenger-dismiss") {
                if source.adapter().dismiss_unread {
                    if let Some(unread) = a.unread {
                        self.discard_unread(unread);
                    }
                }
                self.notice = None;
                self.bell.until = 0.0;
            }
            return;
        }
        if a.source != AlertSource::Internal {
            // 通用状态总线：独立绘制，不影响手机通知 / 验证码卡片的原有布局。
            if let Some(st) = &a.status {
                let tone = status_color(&st.color);
                let progress = st.progress.filter(|v| v.is_finite()).map(|v| v.clamp(0.0, 1.0) as f32);
                let has_detail = !a.body.trim().is_empty();
                let action = status_action(&st.click);
                // 文字/进度条只能占到第一个按钮左边：有「打开」按钮时它在 x=160，
                // 文字从 x=16 起最多 136 宽（留 8px 间距），否则长标题会压到按钮上。
                let text_w = if action.is_some() { 136.0 } else { 206.0 };
                // 状态横幅固定高 44：有副标题/进度条时标题在上、副标题在下；
                // 下载完成、取消这类只有一行字的终态横幅把标题落在正中，否则看着像顶到上沿。
                let title_y = if has_detail || progress.is_some() { 14.0 } else { 22.0 };
                nc.fill(6.0, 10.0, 3.0, 24.0, 1.5, tone);
                nc.centered_text(
                    16.0,
                    title_y,
                    &nc.fit(&a.title, 11.0, W::Semibold, text_w),
                    11.0,
                    W::Semibold,
                    theme::WHITE,
                    H::Left,
                );
                if has_detail {
                    nc.centered_text(
                        16.0,
                        30.0,
                        &nc.fit(&a.body, 10.5, W::Regular, text_w),
                        10.5,
                        W::Regular,
                        theme::GRAY,
                        H::Left,
                    );
                }
                if let Some(p) = progress {
                    nc.fill(16.0, 37.0, text_w, 2.0, 1.0, Color32::from_gray(60));
                    nc.fill(16.0, 37.0, text_w * p, 2.0, 1.0, tone);
                }
                if let Some((label, act)) = action {
                    if notice_button(&nc, 160.0, 12.0, 60.0, label, "status-action") {
                        match act {
                            StatusAct::Shell(cmd) => _cmds.push(cmd),
                            StatusAct::Focus(on) => self.set_focus_running(on),
                            StatusAct::Quiet(minutes) => self.set_quiet(minutes),
                            StatusAct::Page(page) => self.show_page(page),
                        }
                    }
                }
                if notice_button(&nc, 226.0, 12.0, 60.0, "关闭", "external-dismiss") {
                    self.notice = None;
                    self.bell.until = 0.0;
                }
                return;
            }
            // 手机通知优先用手机连接自带的 App 图标，没图标才回退到铃铛。
            let icon = phone_icon(&nc, &a.title, &mut self.phone_icons);
            if !icon {
                crate::paint::bell(
                    &nc,
                    310.0,
                    22.0,
                    theme::GRAY,
                    crate::paint::bell_swing(self.t - a.at),
                );
                nc.circle(314.0, 17.5, 2.0, Color32::from_rgb(255, 72, 72));
            }
            // 有图标时文字整体右移，避免压在图标上。
            let text_x = if icon { 44.0 } else { 16.0 };
            let text_w = if icon { 170.0 } else { 198.0 };
            nc.centered_text(
                text_x,
                14.0,
                &nc.fit(&a.title, 11.0, W::Semibold, text_w),
                11.0,
                W::Semibold,
                theme::WHITE,
                H::Left,
            );
            // 验证码卡片：大号数字 + 一键复制（otp::extract 有打分门槛，普通消息不会误判）。
            // 短信从正文提取；邮件验证码只从邮件数据读，通知与历史都不留明文。
            let mail_code = matches!(&a.source,AlertSource::External(id) if id=="mail-code")
                .then(|| self.mail.code_item().and_then(|m| m.code.clone()))
                .flatten();
            if let Some(code) =
                mail_code.or_else(|| crate::otp::extract("", &a.body, &[]).map(|c| c.text))
            {
                nc.centered_text(text_x, 30.0, &code, 20.0, W::Bold, theme::WHITE, H::Left);
                if notice_button(&nc, 160.0, 12.0, 60.0, "复制", "phone-code-copy") {
                    _cmds.push(Cmd::CopyOtp(code));
                }
            } else {
                nc.centered_text(
                    text_x,
                    30.0,
                    &nc.fit(&a.body, 10.5, W::Regular, text_w),
                    10.5,
                    W::Regular,
                    theme::GRAY,
                    H::Left,
                );
            }
            if notice_button(&nc, 226.0, 12.0, 60.0, "关闭", "external-dismiss") {
                self.notice = None;
                self.bell.until = 0.0;
            }
            return;
        }
        if let Some((meeting, _)) = &a.meeting {
            let secondary = Color32::from_gray(174);
            notice_icon(&nc.scaled_static(34.0, 46.0, 36.0 / 28.0), 34.0, 46.0, a);
            let now = chrono::Local::now();
            let start = chrono::DateTime::from_timestamp(meeting.start, 0)
                .unwrap()
                .with_timezone(&chrono::Local);
            let left = meeting.start - now.timestamp();
            let countdown = if left > 0 {
                format!("{} 分钟后", (left + 59) / 60)
            } else {
                "正在开始".into()
            };
            let countdown_width = nc.text_w(&countdown, 10.5, W::Semibold) + 16.0;
            let countdown_x = 344.0 - countdown_width;
            nc.centered_text(
                64.0,
                33.0,
                &start.format("%H:%M").to_string(),
                30.0,
                W::Semibold,
                theme::WHITE,
                H::Left,
            );
            nc.fill(
                countdown_x,
                23.0,
                countdown_width,
                20.0,
                10.0,
                Color32::from_gray(28),
            );
            nc.centered_text(
                countdown_x + countdown_width / 2.0,
                33.0,
                &countdown,
                10.5,
                W::Semibold,
                theme::WHITE,
                H::Center,
            );
            let overflow = (nc.text_w(&meeting.title, size::TITLE, W::Semibold) - 280.0).max(0.0);
            let offset = (((self.t - a.at - 1.2).max(0.0) as f32) * 24.0).min(overflow);
            nc.clipped(64.0, 52.0, 280.0, 24.0).centered_text(
                64.0 - offset,
                64.0,
                &meeting.title,
                size::TITLE,
                W::Semibold,
                theme::WHITE,
                H::Left,
            );
            nc.seg((16.0, 84.0), (344.0, 84.0), 0.6, Color32::from_gray(36));
            let date = format!(
                "{}{}",
                if start.date_naive() == now.date_naive() {
                    "今天 · "
                } else {
                    ""
                },
                start.format("%-m月%-d日")
            );
            nc.centered_text(16.0, 110.0, &date, 11.0, W::Regular, secondary, H::Left);
            let (dismiss, dc) = crate::paint::capsule(
                &nc,
                188.0,
                98.0,
                72.0,
                24.0,
                "meeting-dismiss",
                Color32::from_gray(32),
                Color32::from_gray(48),
            );
            dc.centered_text(
                224.0,
                110.0,
                "关闭",
                10.5,
                W::Semibold,
                theme::WHITE,
                H::Center,
            );
            if dismiss.on_hover_text(crate::t!("extras.dismiss_this_reminder_the_event_is_kept")).clicked() {
                self.notice = None;
                return;
            }
            let (button, bc) = crate::paint::capsule(
                &nc,
                272.0,
                98.0,
                72.0,
                24.0,
                "meeting-action",
                Color32::from_gray(42),
                Color32::from_gray(56),
            );
            bc.centered_text(
                308.0,
                110.0,
                "查看",
                10.5,
                W::Semibold,
                theme::WHITE,
                H::Center,
            );
            if button.clicked() {
                self.notice = None;
                self.open_calendar(Some(meeting.clone()));
            }
            return;
        }
        if a.is_hud() {
            if a.title == "蓝牙设备" {
                let (name, status, battery) = bluetooth_notice_content(&a.body);
                nc.circle(
                    26.0,
                    24.0,
                    14.0,
                    if status == "已连接" {
                        Color32::from_rgb(10, 132, 255)
                    } else {
                        Color32::from_gray(95)
                    },
                );
                let kind = a
                    .bluetooth
                    .map(|(kind, _)| kind)
                    .unwrap_or(crate::bt::DeviceKind::Other);
                device_icon(&nc, kind, 17.0, 15.0, 18.0);
                let right = HUD_W - 14.0;
                let name_end = if let Some(level) = battery {
                    let pct = format!("{level}%");
                    let pct_width = nc.text_w(&pct, 10.5, W::Semibold);
                    let x = right - pct_width - 22.0;
                    nc.stroke(x, 20.0, 15.0, 8.0, 2.0, 1.0, Color32::from_gray(175));
                    nc.fill(x + 15.5, 22.5, 2.0, 3.0, 0.8, Color32::from_gray(175));
                    let fill = 11.0 * level as f32 / 100.0;
                    if fill > 0.0 {
                        nc.fill(
                            x + 2.0,
                            22.0,
                            fill,
                            4.0,
                            1.0,
                            if level <= 20 {
                                theme::RED
                            } else {
                                theme::GREEN
                            },
                        );
                    }
                    nc.centered_text(right, 24.0, &pct, 10.5, W::Semibold, theme::WHITE, H::Right);
                    x - 8.0
                } else {
                    right
                };
                nc.centered_text(
                    49.0,
                    16.0,
                    &nc.fit(name, 11.0, W::Semibold, (name_end - 49.0).max(20.0)),
                    11.0,
                    W::Semibold,
                    theme::WHITE,
                    H::Left,
                );
                nc.centered_text(49.0, 32.0, status, 10.5, W::Regular, theme::GRAY, H::Left);
                return;
            }
            match a.title.as_str() {
                "系统音量" => {
                    nc.poly(
                        &[
                            (17.0, 16.0),
                            (21.0, 16.0),
                            (26.0, 12.0),
                            (26.0, 26.0),
                            (21.0, 22.0),
                            (17.0, 22.0),
                        ],
                        theme::WHITE,
                    );
                    if self.volume_ui.is_some_and(|(_, muted)| muted) {
                        nc.seg((29.0, 16.0), (34.0, 22.0), 1.4, theme::WHITE);
                        nc.seg((34.0, 16.0), (29.0, 22.0), 1.4, theme::WHITE);
                    } else {
                        nc.arc(26.0, 19.0, 5.0, -0.8, 0.8, 1.5, theme::WHITE);
                        nc.arc(26.0, 19.0, 8.0, -0.7, 0.7, 1.3, theme::WHITE);
                    }
                }
                _ => notice_icon(&nc, 24.0, 19.0, a),
            }
            if a.title == "系统音量" {
                self.draw_volume_hud(&nc);
            } else {
                let (title, body) = if a.title == "键盘输入语言" {
                    ("输入语言", a.body.as_str())
                } else if a.title == "已切换电池供电" {
                    ("电池供电", a.body.as_str())
                } else if a.title == "网络连接" {
                    a.body
                        .split_once(" · ")
                        .unwrap_or(("网络", a.body.as_str()))
                } else {
                    (a.title.as_str(), a.body.as_str())
                };
                nc.centered_text(
                    48.0,
                    19.0,
                    &nc.fit(title, 11.0, W::Semibold, 90.0),
                    11.0,
                    W::Semibold,
                    theme::WHITE,
                    H::Left,
                );
                nc.centered_text(
                    HUD_W - 16.0,
                    19.0,
                    &nc.fit(body, 10.5, W::Regular, 92.0),
                    10.5,
                    W::Regular,
                    if a.title == "大写锁定" && a.body == "已开启"
                        || a.title == "网络连接" && a.body.contains("已连接")
                    {
                        theme::GREEN
                    } else {
                        theme::GRAY
                    },
                    H::Right,
                );
            }
        } else {
            let is_sit = a.health() == Some(HealthReminder::Sit);
            let is_water = a.health() == Some(HealthReminder::Water);
            let is_focus = a.page == 1;
            let is_power = a.title == "电量偏低";
            notice_icon(&nc, 22.0, 22.0, a);
            let max = if is_water || is_sit { 125.0 } else { 195.0 };
            nc.centered_text(
                43.0,
                14.0,
                &nc.fit(&a.title, 11.0, W::Semibold, max),
                11.0,
                W::Semibold,
                theme::WHITE,
                H::Left,
            );
            nc.centered_text(
                43.0,
                30.0,
                &nc.fit(&a.body, 10.5, W::Regular, max),
                10.5,
                W::Regular,
                theme::GRAY,
                H::Left,
            );
            if is_sit {
                if notice_button(&nc, 181.0, 12.0, 62.0, "知道了", "sit-confirm-read") {
                    self.confirm_health_reminder(HealthReminder::Sit);
                }
                if notice_button(&nc, 250.0, 12.0, 68.0, "起身了", "sit-confirm") {
                    self.notice = None;
                    self.stood_up();
                }
            } else if is_water {
                if notice_button(&nc, 181.0, 12.0, 62.0, "知道了", "water-confirm-read") {
                    self.confirm_health_reminder(HealthReminder::Water);
                }
                if notice_button(&nc, 250.0, 12.0, 68.0, "喝一口", "water-confirm") {
                    self.notice = None;
                    self.drink_water();
                }
            } else {
                let label = if is_focus {
                    "开始"
                } else if is_power {
                    "知道了"
                } else {
                    "查看"
                };
                if notice_button(&nc, 257.0, 12.0, 60.0, label, "notice-action") {
                    self.notice = None;
                    if is_power {
                        return;
                    }
                    if is_focus {
                        self.pomo.running = true;
                    } else if a.page < 6 {
                        self.show_page(a.page);
                        if a.page == 4 {
                            let order = self.todos.display_order(&self.today);
                            if let Some(index) = order.iter().position(|&i| {
                                self.todos.items[i].text == a.body
                                    && !self.todos.items[i].done_for(&self.today)
                            }) {
                                self.todo_first = index;
                            }
                        }
                    } else {
                        self.settings_tab = 6;
                        self.open_settings();
                    }
                }
            }
            if let Some(kind) = a.health() {
                if nc
                    .hit(0.0, 0.0, 175.0, 44.0, "health-notice-confirm")
                    .clicked()
                {
                    self.confirm_health_reminder(kind);
                }
            }
        }
    }
    /// v0.5.4：可交互音量条。样式参考 oyenza-studio（MIT）的 HUD 音量条：
    /// 圆角胶囊、填充缓动、拖动时加粗并出现手柄；拖动/滚轮改音量，点喇叭静音。
    pub(crate) fn draw_volume_hud(&mut self, nc: &Card) {
        let (v, muted) = self.volume_ui.unwrap_or((0, false));
        let v = v.min(100);
        // 喇叭：点击静音 / 恢复
        let icon = nc.hit(12.0, 9.0, 28.0, 22.0, "volume-mute");
        if icon.clicked() && nc.live {
            self.volume_ui = Some((v, !muted));
            self.volume_quiet_until = self.t + 0.9;
            self.pending.push(Cmd::ToggleMute);
        }
        // 滑条：拖动 / 点击定位；滚轮微调
        let track = nc.hit_drag(HUD_TRACK_X, 8.0, HUD_TRACK_W, 24.0, "volume-track");
        let mut want: Option<u32> = None;
        if track.dragged() || track.clicked() {
            if let Some(p) = track.interact_pointer_pos() {
                let x = nc.to_local(p).x;
                want = Some(
                    (((x - HUD_TRACK_X) / HUD_TRACK_W) * 100.0)
                        .clamp(0.0, 100.0)
                        .round() as u32,
                );
            }
        } else if nc.live && track.hovered() {
            let dy = crate::app::raw_scroll_y(nc.ui.ctx());
            if dy.abs() > 0.5 {
                want = Some(((v as f32 + (dy / 120.0) * 4.0).clamp(0.0, 100.0)).round() as u32);
            }
        }
        if let Some(nv) = want {
            if self.volume_ui.map(|(o, _)| o) != Some(nv) || muted {
                self.volume_ui = Some((nv, false));
                self.volume_quiet_until = self.t + 0.9;
                self.pending.push(Cmd::SetVolume(nv));
            }
        }
        let (v, muted) = self.volume_ui.unwrap_or((v, muted));
        let pressed = track.dragged()
            || track.is_pointer_button_down_on()
            || icon.is_pointer_button_down_on();
        let target = if muted { 0.0 } else { v as f32 / 100.0 };
        self.volume_a = crate::anim::approach(
            self.volume_a,
            target,
            if pressed { 34.0 } else { 13.0 },
            self.dt,
        );
        let h = if pressed { 7.0 } else { 5.0 };
        let y = 19.0 - h / 2.0;
        nc.fill(
            HUD_TRACK_X,
            y,
            HUD_TRACK_W,
            h,
            h / 2.0,
            Color32::from_white_alpha(if pressed { 46 } else { 34 }),
        );
        if self.volume_a > 0.0 {
            let w = (HUD_TRACK_W * self.volume_a).max(h);
            let col = if muted {
                Color32::from_gray(150)
            } else {
                theme::WHITE
            };
            nc.fill(HUD_TRACK_X, y, w, h, h / 2.0, col);
            nc.fill(
                HUD_TRACK_X,
                y + 0.8,
                (w - 1.2).max(0.0),
                h * 0.4,
                h * 0.2,
                Color32::from_white_alpha(64),
            );
            if pressed {
                nc.circle(HUD_TRACK_X + w - h / 2.0, y + h / 2.0, h * 0.95, col);
            }
        }
        let label = if muted {
            "静音".to_string()
        } else {
            format!("{v}%")
        };
        nc.centered_text(
            HUD_W - 26.0,
            19.0,
            &label,
            10.5,
            if pressed { W::Semibold } else { W::Regular },
            if muted { theme::GRAY } else { theme::WHITE },
            H::Center,
        );
    }
}
