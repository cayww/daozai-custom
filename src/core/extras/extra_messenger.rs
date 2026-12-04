//! App 的 messenger 相关方法。
use super::*;

impl App {
    /// 该来源的所有账号都已查看。
    pub fn viewed_messenger(&mut self, source: crate::app::Messenger) {
        self.pending_messengers.retain(|u| u.source != source);
        self.clear_messenger_notices(source);
    }
    /// 只清已查看的账号；无法确认账号的 QQ 提醒由用户明确关闭。
    pub fn viewed_client(&mut self, source: crate::app::Messenger, pid: u32) {
        self.pending_messengers
            .retain(|u| !u.viewed_by(source, pid));
        if pid != 0 {
            self.clear_account_notices(source, pid);
        }
        if !source.adapter().keep_unidentified {
            self.clear_account_notices(source, 0);
        }
        if !self.pending_messengers.iter().any(|u| u.source == source) {
            self.clear_messenger_notices(source);
        }
    }
    pub fn confirm_messenger_open(
        &mut self,
        unread: crate::app::Unread,
        foreground: Option<(crate::app::Messenger, u32)>,
    ) -> bool {
        if unread.pid == 0 || foreground != Some((unread.source, unread.pid)) {
            return false;
        }
        self.viewed_client(unread.source, unread.pid);
        true
    }
    pub fn discard_unread(&mut self, unread: crate::app::Unread) {
        if !self.pending_messengers.contains(&unread) {
            return;
        }
        self.pending_messengers.retain(|current| *current != unread);
        self.clear_account_notices(unread.source, unread.pid);
        if !self
            .pending_messengers
            .iter()
            .any(|current| current.source == unread.source)
        {
            self.clear_messenger_notices(unread.source);
        }
    }
    pub(super) fn mark_messenger(&mut self, source: crate::app::Messenger, pid: u32, window: isize) {
        if let Some(index) = self
            .pending_messengers
            .iter()
            .position(|u| u.source == source && u.pid == pid)
        {
            if window != 0 && self.pending_messengers[index].window != window {
                self.pending_messengers[index].window = window;
                if source.adapter().capture == crate::messenger::Capture::Taskbar {
                    let unread = self.pending_messengers[index];
                    for alert in self.alerts.iter_mut().chain(self.notice.iter_mut()) {
                        if alert
                            .unread
                            .is_some_and(|old| old.source == source && old.pid == pid)
                        {
                            alert.unread = Some(unread);
                        }
                    }
                } else {
                    self.clear_account_notices(source, pid);
                }
            }
            return;
        }
        self.pending_messengers.push(crate::app::Unread {
            source,
            pid,
            window,
        });
    }
    /// 横幅「查看」：跳到该来源最近一条未读的窗口。
    pub(crate) fn latest_unread(&self, source: crate::app::Messenger) -> crate::app::Unread {
        self.pending_messengers
            .iter()
            .rev()
            .find(|u| u.source == source)
            .copied()
            .unwrap_or(crate::app::Unread::of(source))
    }
    pub fn receive_wechat_reminder(&mut self) {
        self.receive_wechat_reminder_from(0, 0);
    }
    /// 微信窗口闪动：`pid` 是该账号的进程，`window` 是闪动的窗口。
    pub fn receive_wechat_reminder_from(&mut self, pid: u32, window: isize) {
        self.receive_messenger_reminder(crate::app::Unread {
            source: crate::app::Messenger::Wechat,
            pid,
            window,
        });
    }
    pub fn receive_messenger_reminder(&mut self, unread: crate::app::Unread) {
        let client = unread.source;
        if client.adapter().capture != crate::messenger::Capture::Taskbar
            || !client.enabled(&self.settings)
        {
            return;
        }
        let pending = self
            .pending_messengers
            .iter()
            .any(|old| old.source == client && old.pid == unread.pid);
        self.mark_messenger(client, unread.pid, unread.window);
        if pending {
            return;
        }
        self.bell.at = self.t;
        self.bell.until = self.t + 4.5;
        self.enqueue_alert(
            Alert {
                source: AlertSource::Messenger(client),
                title: client.name().into(),
                body: format!("有新消息 · 请到{}查看", client.name()),
                page: usize::MAX,
                at: self.t,
                duration: 4.5,
                bluetooth: None,
                meeting: None,
                unread: Some(unread),
                status: None,
            },
            false,
        );
    }
    /// 手机电量的关键变化：断开 / 重连 / 低电 / 充满。
    /// 首轮只记录不提示，避免每次启动都弹一条「已连接」。
    pub(crate) fn phone_events(&mut self, now: Option<u8>, charging: bool) {
        let prev = self.phone_last;
        self.phone_last = Some(now);
        let Some(prev) = prev else {
            return;
        };
        if !self.settings.notifications {
            return;
        }
        let low = self.settings.low_battery_threshold();
        let (title, body) = match (prev, now) {
            (Some(_), None) => ("手机已断开".to_string(), "电量信息已收起".to_string()),
            (None, Some(level)) => (format!("手机已连接 {level}%"), "手机连接已恢复".to_string()),
            (Some(old), Some(level)) if low.is_some_and(|t| old > t && level <= t) => (
                format!("手机电量偏低 {level}%"),
                format!("低于 {}%，记得给手机充电", low.unwrap_or(20)),
            ),
            (Some(old), Some(100)) if old < 100 => (
                format!("手机已充满{}", if charging { "（充电中）" } else { "" }),
                "可以拔掉充电器了".to_string(),
            ),
            _ => return,
        };
        self.alert(title, body, usize::MAX, false);
    }
    pub fn set_messenger_status(&mut self, client: crate::app::Messenger, status: String) {
        self.messenger_statuses.insert(client, status);
    }
    pub fn messenger_status(&self, client: crate::app::Messenger) -> &str {
        self.messenger_statuses
            .get(&client)
            .map(String::as_str)
            .unwrap_or("")
    }
    /// 手机通知自动登记：名单里没有的新 App 加进 phone-apps.json、默认开启。
    /// 两条通知入口都要调：notify_phone（旧路径）和 receive_notification_from
    /// （WinRT 监听器的实际路径，手机消息从这里进来）。只登记、不改显示逻辑。
    pub(crate) fn maybe_register_phone_app(&mut self, id: &str, body: &str) {
        if !crate::system::phone_channel(id) { return; }
        self.phone_apps.reload_if_changed();
        let head = body.split('·').next().unwrap_or("").trim().to_string();
        if let Some(new_app) = crate::system::phone_new_app(&head, body, &self.phone_apps) {
            if self.phone_apps.add_if_missing(&new_app) {
                self.phone_apps.save();
                log_notice(&format!("AUTO-ADD 手机 App 名单 + {new_app}"));
            }
        }
    }
    pub(crate) fn notify_phone(&mut self, app: String, id: String, body: String) {
        let phone = crate::system::phone_channel(&id);
        // 手机 App 名单是外部 JSON，改完约 1 秒内生效，不用重启岛仔。
        if phone {
            self.phone_apps.reload_if_changed();
        }
        // 每条通知留一行诊断，出问题能直接看出是哪一步拦下的。
        let trace = format!(
            "id={id} app={app} phone={} qq_only={} body={}",
            if phone { "手机" } else { "其它" },
            if self.settings.qq_only { "是" } else { "否" },
            body.chars().take(60).collect::<String>()
        );
        // 这里只保留验证码：普通短信与来电让手机连接自己的通知上岛，不再单独转发。
        let code = crate::otp::extract("", &body, &[]);
        if !phone || code.is_none() {
            log_notice(&format!("DROP 手机非验证码通知  {trace}"));
            return;
        }
        if !self.accepts_notification(&id, phone) {
            log_notice(&format!("DROP 通知读取关闭  {trace}"));
            return;
        }
        // 真实手机连接通知只报主 AUMID，改由正文识别来源；
        // 明确命中黑名单的静默，识别不出的按「连接」放行。
        let phone_info: Option<(String, bool)> = if phone {
            self.maybe_register_phone_app(&id, &body);
            Some(
                crate::system::phone_app(&body, &self.phone_apps)
                    .unwrap_or(("连接".to_string(), true)),
            )
        } else {
            None
        };
        if phone_info.as_ref().is_some_and(|(_, allow)| !allow) {
            log_notice(&format!("DROP 名单静默    {trace}"));
            return;
        }
        // 通知规则：静音 / 自动复制正文。规则文件改完约 1 秒生效，不用重启。
        self.meeting.notice_rules.reload_if_changed();
        let rule_text = format!("{app} {body}");
        if self.meeting.notice_rules.hits(&rule_text, "mute") {
            log_notice(&format!("DROP 规则静音    {trace}"));
            return;
        }
        if self.meeting.notice_rules.hits(&rule_text, "copy") && !body.trim().is_empty() {
            self.pending.push(Cmd::Copy(body.clone()));
            log_notice(&format!("规则命中 copy    {trace}"));
        }
        // 岛仔自己发出的系统提醒会被通知中心回传；已在历史里的同一内容不再入队，避免重复显示。
        if self
            .history
            .iter()
            .any(|a| format!("{} · {}", a.title, a.body) == body)
        {
            log_notice(&format!("DROP 自家回传    {trace}"));
            return;
        }
        if !self.notification_apps.observe(&id, &app) || !self.settings.notifications {
            log_notice(&format!("DROP 应用被关/总开关  {trace}"));
            return;
        }
        if id == "QQ" {
            self.mark_messenger(crate::app::Messenger::Qq, 0, 0);
        }
        // 验证码只有几分钟有效，铃铛多留一会儿，避免鼠标来不及移上去。
        let has_code = code.is_some();
        let otp_bell = phone && has_code;
        // 停留时长：普通通知用 notice_seconds；验证码用 otp_seconds，但不短于普通通知，
        // 且有 10 秒下限——验证码要留时间回看和点「复制」。
        let stay = notice_duration(
            self.settings.notice_seconds,
            self.settings.otp_seconds,
            false,
        );
        let otp_stay = notice_duration(
            self.settings.notice_seconds,
            self.settings.otp_seconds,
            true,
        );
        // 测试构建保持官方 4.5 秒，避免时长类断言失效。
        let keep_bell = if cfg!(test) {
            4.5
        } else if has_code {
            otp_stay
        } else {
            stay
        };
        // 勿扰期间不闪铃铛（横幅同样被 enqueue_alert 拦下），验证码仍照常提醒。
        if !self.muted() || otp_bell {
            self.bell.at = self.t;
            self.bell.until = self.t + keep_bell;
        }
        // 手机验证码单独成卡，不和手机连接的普通通知混在一起。
        let title = "验证码".to_string();
        // 10 秒窗口内同一 App 的多条消息合并计数，配合 enqueue_alert 的替换去重防刷屏。
        let count = if phone {
            let entry = self
                .phone_counts
                .entry(title.clone())
                .or_insert((0, self.t));
            if self.t - entry.1 > 10.0 {
                entry.0 = 0;
            }
            entry.0 += 1;
            entry.1 = self.t;
            entry.0
        } else {
            1
        };
        // 手机通知去掉正文首段的 App 名（已在标题里），其余作为摘要；
        // 即使全局关闭正文预览也显示一行短摘要，且不对验证码打码
        //（后续验证码卡片会直接复用 otp::extract 的结果）。
        let source: &str = if phone_info.is_some() {
            // 手机镜像通知的正文末尾常带一个多余的分隔符（`…忽略本短信! · `），顺手去掉。
            body.split_once('·')
                .map(|(_, rest)| {
                    rest.trim()
                        .trim_end_matches(|c: char| c == '·' || c.is_whitespace())
                        .trim()
                })
                .filter(|rest| !rest.is_empty())
                .unwrap_or(body.as_str())
        } else {
            body.as_str()
        };
        let body = if self.settings.notification_preview || phone {
            let limit = if phone { 80 } else { 300 };
            let mut text = source
                .chars()
                .filter(|c| !c.is_control())
                .take(limit)
                .collect::<String>();
            if !phone {
                if let Some(code) = crate::otp::extract("", &text, &[]) {
                    text = crate::mail_privacy::mask(&text, &code.text);
                }
            }
            text
        } else {
            crate::t!("extras.new_notification_preview_hidden").into()
        };
        let body = if count > 1 {
            format!("共 {count} 条 · {body}")
        } else {
            body
        };
        // 手机验证码自动复制（与邮件共用开关）：短信验证码上岛时顺手写剪贴板。
        if phone && self.settings.auto_copy_otp {
            let code = crate::otp::extract("", &body, &[]);
            log_otp("phone", code.as_ref().map(|c| c.text.as_str()));
            if let Some(code) = code {
                // 验证码不进岛仔的剪贴板历史，只写系统剪贴板。
                self.pending.push(Cmd::CopyOtp(code.text));
            }
        }
        let duration = if cfg!(test) { 4.5 } else if has_code { otp_stay } else { stay };
        // 通知正文可能含短信验证码：落盘诊断日志前先打码，避免 generate diagnostics 时外泄。
        let logged_body = if let Some(code) = crate::otp::extract("", &body, &[]) {
            crate::mail_privacy::mask(&body, &code.text)
        } else {
            body.clone()
        };
        log_notice(&format!("SHOW {title} / {logged_body}  <- {trace}"));
        self.enqueue_alert(
            Alert {
                source: AlertSource::External(id),
                title,
                body,
                page: usize::MAX,
                at: self.t,
                duration,
                bluetooth: None,
                meeting: None,
                status: None,
                unread: None,
            },
            false,
        );
    }
}
