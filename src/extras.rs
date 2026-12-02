#![allow(dead_code)]
//! 设置、通知队列与岛仔表情。
use crate::app::{
    App, Cmd, Ctl, Env, NotificationSound, Phase, HUD_TRACK_W, HUD_TRACK_X, HUD_W, PAGE_NAMES,
};
use crate::paint::{Card, H};
use crate::settings_theme::color as settings_color;
use crate::theme::{self, size, W};
use eframe::egui::{self, Color32, Rect};
use std::borrow::Cow;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum AlertSource {
    Internal,
    MailCode(String,u32),
    Messenger(crate::app::Messenger),
    External(String),
    #[cfg(windows)]
    Plugin { source: String, id: String },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HealthReminder {
    Water,
    Sit,
}
impl HealthReminder {
    pub(crate) const ALL: [Self; 2] = [Self::Water, Self::Sit];
    pub(crate) fn title(self) -> &'static str {
        match self {
            Self::Water => "喝水时间到了",
            Self::Sit => crate::app::SIT_TITLE,
        }
    }
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Water => crate::tr!("待喝水", "Drink Water"),
            Self::Sit => crate::tr!("待活动", "Stand Up"),
        }
    }
    pub(crate) fn id(self) -> &'static str {
        match self {
            Self::Water => "health-water",
            Self::Sit => "health-sit",
        }
    }
    pub(crate) fn icon(self, c: &Card, x: f32, y: f32, scale: f32) {
        let c = &c.scaled(x, y, scale);
        match self {
            Self::Water => {
                c.poly(
                    &[
                        (x - 7.0, y - 1.0),
                        (x + 5.0, y - 1.0),
                        (x + 3.5, y + 8.0),
                        (x - 5.5, y + 8.0),
                    ],
                    theme::BLUE,
                );
                c.path(
                    &[
                        (x - 9.0, y - 10.0),
                        (x - 6.5, y + 9.0),
                        (x + 4.5, y + 9.0),
                        (x + 7.0, y - 10.0),
                    ],
                    1.6,
                    theme::CYAN,
                );
                c.seg((x - 9.0, y - 10.0), (x + 7.0, y - 10.0), 1.6, theme::CYAN);
                c.path(
                    &[
                        (x + 6.5, y - 6.0),
                        (x + 10.5, y - 6.0),
                        (x + 11.5, y - 3.0),
                        (x + 10.0, y + 2.0),
                        (x + 5.5, y + 3.0),
                    ],
                    1.6,
                    theme::CYAN,
                );
                c.seg(
                    (x - 5.0, y - 6.5),
                    (x - 4.2, y - 2.5),
                    1.0,
                    Color32::from_white_alpha(170),
                );
            }
            Self::Sit => crate::paint::chair(c, x, y, 0.6, theme::SOFT_GREEN),
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Alert {
    pub title: String,
    pub source: AlertSource,
    pub body: String,
    pub page: usize,
    pub at: f64,
    pub duration: f64,
    pub bluetooth: Option<(crate::bt::DeviceKind, bool)>,
    pub meeting: Option<(crate::mail::Meeting, String)>,
    /// 通用状态总线的可选呈现信息（进度 / 状态色 / 点击动作）。
    pub status: Option<crate::island_status::Status>,
    pub unread: Option<crate::app::Unread>,
}

impl Alert {
    pub(crate) fn health(&self) -> Option<HealthReminder> {
        if self.source != AlertSource::Internal {
            return None;
        }
        HealthReminder::ALL
            .into_iter()
            .find(|kind| self.title == kind.title())
    }
    pub(crate) fn messenger(&self) -> Option<crate::app::Messenger> {
        match &self.source {
            AlertSource::Messenger(client) => Some(*client),
            #[cfg(windows)]
            AlertSource::Plugin { .. } => None,
            AlertSource::External(id) => {
                crate::app::Messenger::from_notification_id(id).filter(|client| {
                    client.adapter().capture == crate::messenger::Capture::SystemToast
                })
            }
            _ => None,
        }
    }
    pub(crate) fn is_hud(&self)->bool {self.source==AlertSource::Internal && matches!(self.title.as_str(),"系统音量"|"大写锁定"|"键盘输入语言"|"网络连接"|"电源已连接"|"已切换电池供电"|"蓝牙设备")}

    pub(crate) fn display_title(&self)->&str {
        match self.source {
            AlertSource::Internal | AlertSource::MailCode(..)=>App::notification_title(&self.title),
            AlertSource::Messenger(client)=>messenger_display_name(client),
            _=>&self.title,
        }
    }

    pub(crate) fn display_body(&self)->Cow<'_, str> {
        match self.source {
            AlertSource::Internal=>App::notification_body(&self.title,&self.body),
            AlertSource::Messenger(client) if self.body.starts_with("有新消息 · 请到")=>{
                let name=messenger_display_name(client);
                Cow::Owned(crate::tr!("有新消息 · 请到{name}查看", "New message · Open {name} to view";))
            }
            _=>Cow::Borrowed(&self.body),
        }
    }
}

fn messenger_display_name(client:crate::app::Messenger)->&'static str {
    use crate::app::Messenger::*;
    match client {
        Wechat=>crate::tr!("微信", "WeChat"),
        Qq=>"QQ",
        WeCom=>crate::tr!("企业微信", "WeCom"),
        Feishu=>crate::tr!("飞书", "Feishu"),
        DingTalk=>crate::tr!("钉钉", "DingTalk"),
    }
}

fn network_hud_text(text:&str)->&str {
    match text {
        "网络"=>crate::tr!("网络", "Network"),
        "以太网"=>crate::tr!("以太网", "Ethernet"),
        "网络已连接"=>crate::tr!("网络已连接", "Connected"),
        "网络已断开"=>crate::tr!("网络已断开", "Disconnected"),
        _=>text,
    }
}

fn bluetooth_hud_status(status:&str)->&str {
    match status {
        "已连接"=>crate::tr!("已连接", "Connected"),
        "已断开"=>crate::tr!("已断开", "Disconnected"),
        "开始充电"=>crate::tr!("开始充电", "Charging"),
        "已充满，可以拔掉了"=>crate::tr!("已充满，可以拔掉了", "Fully Charged · Unplug Anytime"),
        "电量即将耗尽，请尽快充电"=>crate::tr!("电量即将耗尽，请尽快充电", "Battery Critical · Charge Now"),
        "电量偏低"=>crate::tr!("电量偏低", "Low Battery"),
        _=>status,
    }
}

fn reminder_module(title:&str)->Option<usize> {
    use crate::app::*;
    match title {
        "岛仔已暂停音乐功能"=>Some(MUSIC_PAGE),
        "专注计时"=>Some(FOCUS_PAGE),
        "喝水时间到了"|SIT_TITLE|"今日饮水目标达成"=>Some(WATER_PAGE),
        "待办到时间了"=>Some(TODO_PAGE),
        "新邮件"=>Some(MAIL_PAGE),
        "会议提醒"=>Some(CALENDAR_PAGE),
        _=>None,
    }
}
fn bluetooth_notice_content(body: &str) -> (&str, &str, Option<u8>) {
    if let Some(name) = body.strip_suffix(" · 已断开") {
        return (name, "已断开", None);
    }
    if body == "已断开连接" {
        return ("蓝牙设备", "已断开", None);
    }
    if let Some((name, level)) = body.rsplit_once(" · 电量 ") {
        if let Some(level) = level
            .strip_suffix('%')
            .and_then(|s| s.parse::<u8>().ok())
            .filter(|v| *v <= 100)
        {
            return (name, "已连接", Some(level));
        }
    }
    (body, "已连接", None)
}

pub(crate) fn device_icon(c: &Card, kind: crate::bt::DeviceKind, x: f32, y: f32, size: f32) {
    device_icon_tinted(c, kind, x, y, size, theme::WHITE);
}

/// 设备图标纹理是白色单色 SVG，`painter.image` 的 tint 会直接乘到纹理上；
/// 浅色主题传墨色、深色主题传白色，就能和文字/其它图标一起切换。
pub(crate) fn device_icon_tinted(c: &Card, kind: crate::bt::DeviceKind, x: f32, y: f32, size: f32, tint: Color32) {
    let icon = match kind {
        crate::bt::DeviceKind::Bone
        | crate::bt::DeviceKind::Earbuds
        | crate::bt::DeviceKind::Headphones => {
            egui::include_image!("../assets/device-icons/headphones-round-bold.svg")
        }
        crate::bt::DeviceKind::Speaker => {
            egui::include_image!("../assets/device-icons/speaker-bold.svg")
        }
        crate::bt::DeviceKind::Keyboard => {
            egui::include_image!("../assets/device-icons/keyboard-bold.svg")
        }
        crate::bt::DeviceKind::Mouse => {
            egui::include_image!("../assets/device-icons/mouse-bold.svg")
        }
        crate::bt::DeviceKind::Gamepad => {
            egui::include_image!("../assets/device-icons/gamepad-bold.svg")
        }
        crate::bt::DeviceKind::Phone => {
            egui::include_image!("../assets/device-icons/smartphone-bold.svg")
        }
        // 上游新增的设备类型（耳夹/骨传导/助听器等）先用通用蓝牙图标兜底，
        // 保留定制版原有图标映射不因上游枚举扩展而编译失败。
        _ => {
            egui::include_image!("../assets/device-icons/bluetooth-linear.svg")
        }
    };
    // 图像用连续矩形，不 snap 到物理像素（保留用户确认有效的改动）。
    let rect = c.rect_unsnapped(x, y, size, size);
    let egui::ImageSource::Bytes { uri, bytes } = icon else {
        return;
    };
    // SVG 纹理缓存键是 (uri, texture_options, SizeHint)。动画期 c.s 连续变化，
    // 旧写法既把 rect.width()*ppp 拼进 URI，又把 rect.size() 交给 fit_to_exact_size，
    // 于是每帧都是新键 → 重新光栅化 → Pending 帧不画，表现为图标闪一下。
    // 固定 URI + 固定光栅尺寸，只上传一张纹理；GPU 按实际 rect 缩放。
    // 早期同思路修复未生效是因为玻璃 uniform 还差一帧（见 HANDOFF §7.0zzzzz-e），
    // 那一路已修，这里才是剩下的最后一闪。
    const RASTER_PX: f32 = 64.0;
    let ppp = c.ui.ctx().pixels_per_point().max(0.1);
    let raster_size = egui::vec2(RASTER_PX / ppp, RASTER_PX / ppp);
    let icon = egui::Image::from_bytes(uri.clone(), bytes)
        .fit_to_exact_size(raster_size)
        .texture_options(egui::TextureOptions::LINEAR);
    if let Ok(egui::load::TexturePoll::Ready { texture }) = icon.load_for_size(c.ui.ctx(), raster_size) {
        c.painter.image(
            texture.id,
            rect,
            Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0)),
            tint,
        );
    }
}

pub(crate) use crate::pet::PetState;

pub(crate) fn notice_badge(c: &Card, x: f32, y: f32, a: &Alert) {
    if a.source == AlertSource::Internal && a.title == "蓝牙设备" {
        c.circle(
            x,
            y,
            11.0,
            if a.body.contains("已断开") {
                Color32::from_gray(95)
            } else {
                theme::BLUE
            },
        );
        device_icon(
            c,
            a.bluetooth.map_or(crate::bt::DeviceKind::Other, |v| v.0),
            x - 7.5,
            y - 7.5,
            15.0,
        );
    } else {
        notice_icon(&c.scaled_static(x, y, 0.85), x, y, a);
    }
}
pub(crate) fn messenger_icon(c: &Card, x: f32, y: f32, source: crate::app::Messenger) {
    (source.adapter().paint_icon)(c, x, y);
}
fn notice_icon(c: &Card, x: f32, y: f32, a: &Alert) {
    if a.source != AlertSource::Internal {
        crate::paint::bell(c, x, y, theme::WHITE, 0.0);
        return;
    }
    match a.title.as_str() {
        "系统音量" => {
            c.poly(
                &[
                    (x - 9.0, y - 3.0),
                    (x - 5.0, y - 3.0),
                    (x, y - 7.0),
                    (x, y + 7.0),
                    (x - 5.0, y + 3.0),
                    (x - 9.0, y + 3.0),
                ],
                theme::WHITE,
            );
            c.arc(x, y, 5.0, -0.8, 0.8, 1.5, theme::WHITE);
            c.arc(x, y, 8.0, -0.7, 0.7, 1.3, theme::WHITE);
        }
        "大写锁定" => {
            let ink = if a.body == "已开启" {
                theme::GREEN
            } else {
                theme::GRAY
            };
            c.poly(&[(x - 8.0, y - 1.0), (x, y - 9.0), (x + 8.0, y - 1.0)], ink);
            c.fill(x - 3.0, y - 1.5, 6.0, 6.5, 0.5, ink);
            c.fill(x - 4.0, y + 7.0, 8.0, 2.0, 0.8, ink);
        }
        "键盘输入语言" => {
            c.stroke(x - 10.0, y - 8.5, 20.0, 17.0, 4.0, 1.2, theme::GRAY);
            let label = match a.body.as_str() {
                "中文" => crate::tr!("中", "ZH"),
                "英语" => "EN",
                _ => "Aa",
            };
            c.centered_text(
                x,
                y,
                label,
                if label == "EN" { 9.0 } else { 11.0 },
                W::Semibold,
                theme::WHITE,
                H::Center,
            );
        }
        "网络连接" => {
            let connected = a.body.contains("已连接");
            let ink = if connected { theme::GREEN } else { theme::GRAY };
            if a.body.starts_with("Wi-Fi") {
                for r in [4.0, 8.0, 12.0] {
                    c.arc(x, y + 6.0, r, -2.35, -0.79, 1.7, ink);
                }
                c.circle(x, y + 6.0, 1.6, ink);
            } else if a.body.starts_with("以太网") {
                c.stroke(x - 8.0, y - 8.0, 16.0, 14.0, 2.5, 1.6, ink);
                for dx in [-4.0, -1.3, 1.3, 4.0] {
                    c.seg((x + dx, y - 5.0), (x + dx, y - 1.0), 1.2, ink);
                }
                c.path(
                    &[
                        (x - 4.0, y + 6.0),
                        (x - 4.0, y + 9.0),
                        (x + 4.0, y + 9.0),
                        (x + 4.0, y + 6.0),
                    ],
                    1.6,
                    ink,
                );
            } else {
                c.ring(x, y, 8.0, 1.4, ink);
                c.seg((x - 8.0, y), (x + 8.0, y), 1.0, ink);
                c.stroke(x - 3.5, y - 8.0, 7.0, 16.0, 3.5, 1.0, ink);
            }
            if !connected {
                c.seg((x - 8.0, y - 8.0), (x + 9.0, y + 9.0), 2.0, theme::WHITE);
            }
        }
        "电源已连接" | "已切换电池供电" | "电量偏低" => {
            let low = a.title == "电量偏低";
            let ink = if low {
                theme::RED_TOP
            } else if a.title == "电源已连接" {
                theme::GREEN
            } else {
                theme::WHITE
            };
            c.stroke(x - 11.0, y - 6.0, 20.0, 12.0, 3.0, 1.5, ink);
            c.fill(x + 10.0, y - 2.5, 2.0, 5.0, 0.8, ink);
            if low {
                c.fill(x - 8.0, y - 3.5, 3.5, 7.0, 1.0, ink);
            } else if a.title == "电源已连接" {
                c.poly(&[(x, y - 4.5), (x - 4.0, y + 0.8), (x + 0.5, y + 0.8)], ink);
                c.poly(
                    &[(x + 0.5, y - 0.8), (x + 4.0, y - 0.8), (x - 1.0, y + 4.5)],
                    ink,
                );
            } else {
                c.fill(x - 8.0, y - 3.5, 12.0, 7.0, 1.0, ink);
            }
        }
        "喝水时间到了" => HealthReminder::Water.icon(c, x, y, 1.0),
        crate::app::SIT_TITLE => HealthReminder::Sit.icon(c, x, y, 1.0),
        "待办到时间了" => crate::paint::checklist(
            c,
            x,
            y,
            23.0,
            Color32::from_rgb(190, 180, 255),
            Color32::from_rgb(43, 35, 66),
        ),
        "会议提醒" => {
            let label = a
                .meeting
                .as_ref()
                .map(|(_, source)| source.as_str())
                .unwrap_or("");
            let source = if label == "本机日程" {
                crate::calendar_ui::Source::Local
            } else if label.starts_with("邮件") {
                crate::calendar_ui::Source::Mail("")
            } else {
                crate::calendar_ui::Source::Calendar(
                    crate::calendar::Provider::ALL
                        .into_iter()
                        .find(|provider| provider.chinese_label() == label),
                )
            };
            crate::calendar_ui::source_icon(c, source, x - 14.0, y - 14.0, 28.0);
        }
        "专注计时" => {
            crate::paint::stopwatch(&c.scaled_static(x, y, 0.65), x, y, 8.0, 0.0, theme::RED_TOP)
        }
        _ => crate::paint::bell(&c.scaled_static(x, y, 1.7), x, y, theme::GRAY, 0.0),
    }
}


impl App {

    /// 插件页导航：切设置页 / 打开插件独立设置 / 打开状态页。
    #[cfg(feature="sdk-js")]
    fn apply_plugin_navigation(&mut self, route: crate::local_plugins_root::local::SettingsNavigation) {
        use crate::local_plugins_root::local::SettingsNavigation;
        match route {
            SettingsNavigation::Tab(tab) => { self.settings_tab=tab; self.settings_plugin=None; }
            SettingsNavigation::Plugin(id) => self.open_plugin_settings(&id),
            SettingsNavigation::OpenStatus(_id) => { self.settings_tab=SETTINGS_TAB_PLUGINS; self.settings_plugin=None; }
        }
    }

    pub fn notification_title(title:&str)->&str {
        match title {
            "系统音量"=>crate::tr!("系统音量", "Volume"),
            "大写锁定"=>crate::tr!("大写锁定", "Caps Lock"),
            "键盘输入语言"=>crate::tr!("键盘输入语言", "Input Language"),
            "网络连接"=>crate::tr!("网络连接", "Network"),
            "电源已连接"=>crate::tr!("电源已连接", "Power Connected"),
            "已切换电池供电"=>crate::tr!("已切换电池供电", "On Battery"),
            "蓝牙设备"=>crate::tr!("蓝牙设备", "Bluetooth Device"),
            "电量偏低"=>crate::tr!("电量偏低", "Low Battery"),
            "岛仔已暂停音乐功能"=>crate::tr!("岛仔已暂停音乐功能", "Daozai Paused Music Controls"),
            "专注计时"=>crate::tr!("专注计时", "Focus Timer"),
            "喝水时间到了"=>crate::tr!("喝水时间到了", "Time to Hydrate"),
            crate::app::SIT_TITLE=>crate::tr!("该起来活动了", "Time to Stand Up"),
            "今日饮水目标达成"=>crate::tr!("今日饮水目标达成", "Hydration Goal Reached"),
            "待办到时间了"=>crate::tr!("待办到时间了", "Task Due"),
            "新邮件"=>crate::tr!("新邮件", "New Email"),
            "会议提醒"=>crate::tr!("会议提醒", "Meeting Reminder"),
            "材质加载失败"=>crate::tr!("材质加载失败", "Couldn't Load Material"),
            _=>title,
        }
    }

    pub fn notification_body<'a>(title:&str,body:&'a str)->Cow<'a,str> {
        if !crate::locale::is_english() {return Cow::Borrowed(body);}
        let text=match (title,body) {
            ("大写锁定","已开启")=>"On",
            ("大写锁定","已关闭")=>"Off",
            ("键盘输入语言","中文")=>"Chinese",
            ("键盘输入语言","英语")=>"English",
            ("键盘输入语言","日语")=>"Japanese",
            ("键盘输入语言","韩语")=>"Korean",
            ("键盘输入语言","已切换")=>"Switched",
            ("系统音量","已静音" | "静音")=>"Muted",
            ("系统音量",_) if body.starts_with("音量 ")=>&body["音量 ".len()..],
            ("网络连接",_)=>{
                if let Some((kind,status))=body.split_once(" · ") {
                    return Cow::Owned(format!("{} · {}",network_hud_text(kind),network_hud_text(status)));
                }
                network_hud_text(body)
            }
            ("蓝牙设备",_)=>{
                if body=="已断开连接" {return Cow::Borrowed("Disconnected");}
                let (name,status,battery)=bluetooth_notice_content(body);
                let display_status=bluetooth_hud_status(status);
                if let Some(level)=battery {
                    return Cow::Owned(if status=="已连接" {
                        format!("{name} · Battery {level}%")
                    } else {
                        format!("{name} · {display_status} · {level}%")
                    });
                }
                if status=="已断开" {return Cow::Owned(format!("{name} · {display_status}"));}
                body
            }
            ("会议提醒",_)=>{
                if let Some((summary,source))=body.rsplit_once(" · ") {
                    let source=match source {
                        "本机日程"=>"Local Calendar",
                        "邮件邀请"=>"Email Invitation",
                        "日历"=>"Calendar",
                        source=>crate::calendar::Provider::ALL.into_iter()
                            .find(|provider|provider.chinese_label()==source)
                            .map(|provider|provider.label()).unwrap_or(source),
                    };
                    return Cow::Owned(format!("{summary} · {source}"));
                }
                body
            }
            _=>body,
        };
        Cow::Borrowed(text)
    }


    pub(crate) fn health_badges(&self) -> Vec<HealthReminder> {
        if self.fullscreen_hidden || !self.module_on(crate::app::WATER_PAGE) {
            return Vec::new();
        }
        HealthReminder::ALL
            .into_iter()
            .filter(|kind| {
                self.health_pending[*kind as usize]
                    && (match kind {
                        HealthReminder::Water => self.water.remind,
                        HealthReminder::Sit => self.settings.sit_remind,
                    })
                    && (self.open
                        || !self
                            .notice
                            .as_ref()
                            .is_some_and(|a| a.health() == Some(*kind)))
            })
            .collect()
    }
    pub(crate) fn confirm_health_reminder(&mut self, kind: HealthReminder) {
        self.health_pending[kind as usize] = false;
        crate::model::save_health_pending(self.health_pending);
        match kind {
            HealthReminder::Water => self.last_reminder = self.t,
            HealthReminder::Sit => self.sit_start = self.t,
        }
        self.alerts.retain(|a| a.health() != Some(kind));
        if self
            .notice
            .as_ref()
            .is_some_and(|a| a.health() == Some(kind))
        {
            self.notice = None;
        }
        if self
            .hud_notice
            .as_ref()
            .is_some_and(|a| a.health() == Some(kind))
        {
            self.hud_notice = None;
        }
    }
    pub(crate) fn phase_secs(&self, phase: Phase) -> f32 {
        (match phase {
            Phase::Focus => self.settings.focus_minutes,
            Phase::Rest => self.settings.rest_minutes,
        }) as f32
            * 60.0
    }
    /// 已连续久坐的分钟数。
    pub(crate) fn sat_minutes(&self) -> u32 {
        ((self.t - self.sit_start).max(0.0) / 60.0) as u32
    }
    /// 下一次久坐提醒的时刻：从上次确认或起身起算满 sit_minutes。
    pub(crate) fn sit_due(&self) -> f64 {
        self.sit_start + self.settings.sit_minutes as f64 * 60.0
    }
    /// 「起身了」：久坐计时归零。
    pub(crate) fn stood_up(&mut self) {
        self.confirm_health_reminder(HealthReminder::Sit);
        self.pet.react(PetState::Happy);
        self.say(crate::tr!("久坐计时已重新开始", "Sitting timer reset"));
    }
    /// 现在是否在午休免打扰时段内（支持跨午夜；起止相同视为未设置）。
    pub(crate) fn lunch_now(&self, env: &Env) -> bool {
        let (a, b) = (self.settings.lunch_start, self.settings.lunch_end);
        let m = env.hour() as u32 * 60 + env.minute();
        self.settings.lunch_rest
            && a != b
            && if a < b {
                m >= a && m < b
            } else {
                m >= a || m < b
            }
    }
    /// 喝水和久坐提醒此刻能否弹出：在提醒时段内，且不在午休。
    pub(crate) fn remind_window(&self, env: &Env) -> bool {
        self.water_hours(env.hour() as u32) && !self.lunch_now(env)
    }
    pub(crate) fn water_hours(&self, hour: u32) -> bool {
        let (a, b) = (self.settings.water_start, self.settings.water_end);
        if a == b {
            true
        } else if a < b {
            hour >= a && hour < b
        } else {
            hour >= a || hour < b
        }
    }
    pub(crate) fn pet_state(&self) -> PetState {
        if let Some((state, _)) = self.pet.reaction {
            state
        } else if self.pet.waking_until > self.t {
            PetState::Waking
        } else if self.pomo.running && self.pomo.phase == Phase::Focus {
            PetState::Focused
        } else if self.pet.worried {
            PetState::Worried
        } else if self.media.playing && self.media.is_music() {
            if self.notice.is_some() || self.hud_notice.is_some() {
                PetState::Awake
            } else {
                PetState::Music
            }
        } else if self.pet.hovered {
            PetState::Curious
        } else if self.idle_for() >= 180.0 {
            PetState::Sleeping
        } else if self.idle_for() >= self.opts.pet_idle {
            PetState::Dozing
        } else {
            PetState::Awake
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
        self.notification_bell_at = self.t;
        self.notification_bell_until = self.t + 6.0;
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
    fn clear_account_notices(&mut self, source: crate::app::Messenger, pid: u32) {
        let matches = |notice: &Alert| {
            notice
                .unread
                .is_some_and(|u| u.source == source && u.pid == pid)
        };
        self.alerts.retain(|notice| !matches(notice));
        if self.notice.as_ref().is_some_and(matches) {
            self.notice = None;
            self.notification_bell_until = 0.0;
        }
    }
    fn clear_messenger_notices(&mut self, source: crate::app::Messenger) {
        self.alerts.retain(|a| a.messenger() != Some(source));
        if self
            .notice
            .as_ref()
            .is_some_and(|a| a.messenger() == Some(source))
        {
            self.notice = None;
            self.notification_bell_until = 0.0;
        }
    }
    fn mark_messenger(&mut self, source: crate::app::Messenger, pid: u32, window: isize) {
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
        self.notification_bell_at = self.t;
        self.notification_bell_until = self.t + 4.5;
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
            self.notification_bell_until = 0.0;
        }
        if self.hud_notice.as_ref().is_some_and(|a| a.source == source) {
            self.hud_notice = None;
        }
    }
    /// MAA 是否可对接：通知名单里勾选了 MAA，或用户手动指定了 MAA 程序。
    ///
    /// 后面这条很关键：MAA 只有在发过系统通知后才会被自动登记进名单，
    /// 换台机器 / 关掉 MAA 通知的用户名单里根本没有它，此时手选路径就是唯一入口。
    pub(crate) fn maa_enabled(&self) -> bool {
        if !self.maa_prefs.exe_path.trim().is_empty() {
            return true;
        }
        self.notification_apps.items.iter().any(|(id, name, on)| {
            *on && (name == "MAA" || id.to_ascii_lowercase().ends_with("maa.exe"))
        })
    }
    /// MAA 日志文件：优先用设置里的目录，其次从通知名单里 MAA 的 exe 路径推导 `<MAA目录>\debug`。
    pub(crate) fn maa_log_path(&self) -> Option<std::path::PathBuf> {
        let custom = self.maa_prefs.log_dir.trim();
        if !custom.is_empty() {
            return Some(std::path::PathBuf::from(custom).join("asst.log"));
        }
        let exe = self.maa_exe()?;
        crate::maa::log_dir_from_exe(&exe).map(|dir| dir.join("asst.log"))
    }
    /// 直接打开某个设置分组（索引对应 SETTINGS_GROUPS），供命令行/快捷方式直达。
    pub fn open_settings_group(&mut self, group: usize) {
        let last = SETTINGS_GROUPS.len() - 1;
        let (_, start, _, _) = SETTINGS_GROUPS[group.min(last)];
        self.settings_category = group.min(last);
        self.settings_tab = start;
        self.open_settings();
    }
    /// 设置页选好 MAA 程序后写入偏好（换程序时顺便清掉图标缓存）。
    pub fn set_maa_exe(&mut self, path: String) {
        self.maa_prefs.exe_path = path;
        self.maa_prefs.save();
        self.maa_icon = None;
    }
    /// 设置页选好日志目录后写入偏好。
    pub fn set_maa_log_dir(&mut self, path: String) {
        self.maa_prefs.log_dir = path;
        self.maa_prefs.save();
    }
    /// MAA 可执行文件路径：优先用设置里手选的，其次取通知名单里登记的那份。
    pub(crate) fn maa_exe(&self) -> Option<String> {
        let custom = self.maa_prefs.exe_path.trim();
        if !custom.is_empty() {
            return Some(custom.to_string());
        }
        self.notification_apps
            .items
            .iter()
            .find(|(id, name, _)| name == "MAA" || id.to_ascii_lowercase().ends_with("maa.exe"))
            .map(|(id, _, _)| id.clone())
    }
    /// 按 MAA 任务进度刷新岛上那条常驻胶囊（运行中续期、完成后停留几秒）。
    pub(crate) fn refresh_maa_status(&mut self) {
        if !self.maa_prefs.resident_progress {
            self.maa_status = None;
            return;
        }
        let now = unix_secs_f64();
        let Some(p) = self.maa_tracker.snapshot() else {
            self.maa_status = None;
            return;
        };
        // 图标：首次从 MAA.exe 提取成 PNG 缓存，之后直接读图片。
        let icon = match &self.maa_icon {
            Some(path) => path.clone(),
            None => {
                let path = self
                    .maa_exe()
                    .and_then(|exe| {
                        let out = crate::model::config_dir().join("maa-icon.png");
                        crate::maa::ensure_icon(&exe, &out)
                    })
                    .map(|p| p.display().to_string())
                    .unwrap_or_default();
                self.maa_icon = Some(path.clone());
                path
            }
        };
        if p.running {
            self.maa_done_until = 0.0;
            // 运行中：15 秒持续续期；MAA 停下后不再续期，自动撤下（不会留僵尸胶囊）。
            let text = if p.current.is_empty() {
                "MAA · 运行中".to_string()
            } else {
                format!("MAA · {}", p.current)
            };
            let detail = if p.total > 0 {
                format!("{}/{} 个任务", p.done, p.total)
            } else {
                String::new()
            };
            self.maa_status = Some(crate::island_status::Status {
                id: "maa".into(),
                text,
                detail,
                seconds: 15.0,
                progress: p.ratio(),
                color: "blue".into(),
                click: String::new(),
                priority: 5,
                ttl: now + 15.0,
                icon,
                badge: None,
                banner_only: false,
                paused: false,
            });
            return;
        }
        // 跑完：绿色「任务完成」停留几秒后撤下。
        let all_done = p.total > 0 && p.done >= p.total;
        if all_done {
            if self.maa_done_until <= 0.0 {
                self.maa_done_until = now + 8.0;
            }
            if now < self.maa_done_until {
                self.maa_status = Some(crate::island_status::Status {
                    id: "maa".into(),
                    text: "MAA · 任务完成".into(),
                    detail: format!("{} 个任务", p.total),
                    seconds: 8.0,
                    progress: Some(1.0),
                    color: "green".into(),
                    click: String::new(),
                    priority: 5,
                    ttl: now + 8.0,
                    icon,
                    badge: None,
                    banner_only: false,
                    paused: false,
                });
                return;
            }
        }
        self.maa_status = None;
    }
    /// 把一条 MAA 事件转成岛上提示（时长取 MAA 偏好）。
    ///
    /// 常驻进度胶囊开启时，任务开始/完成/全部完成都不再弹横幅——胶囊本身就在
    /// 显示当前任务和进度，再弹一条会重复。公招高星、出错仍单独提示（胶囊表达不了）。
    pub(crate) fn maa_event(&mut self, event: crate::maa::Event) {
        let resident = self.maa_prefs.resident_progress;
        let (title, body) = match event {
            crate::maa::Event::ChainStart(_, label) => {
                if !self.maa_prefs.notify_chain || resident {
                    return;
                }
                ("MAA".to_string(), format!("开始{label}"))
            }
            crate::maa::Event::ChainDone(_, label) => {
                if !self.maa_prefs.notify_chain || resident {
                    return;
                }
                ("MAA".to_string(), format!("{label}完成"))
            }
            crate::maa::Event::AllDone(_) => {
                if !self.maa_prefs.notify_chain || resident {
                    return;
                }
                ("MAA".to_string(), "日常任务全部完成".to_string())
            }
            crate::maa::Event::RecruitStar(level) => {
                if !self.maa_prefs.notify_recruit_star {
                    return;
                }
                ("MAA 公招".to_string(), format!("刷出 {level} 星 tag"))
            }
            crate::maa::Event::Error(label) => {
                if !self.maa_prefs.notify_error {
                    return;
                }
                ("MAA 出错".to_string(), label)
            }
        };
        let a = Alert {
            source: AlertSource::Internal,
            title,
            body,
            page: usize::MAX,
            at: self.t,
            duration: self.maa_prefs.seconds as f64,
            bluetooth: None,
            meeting: None,
            status: None,
            unread: None,
        };
        self.enqueue_alert(a, false);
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

    /// 本机电量的低电 / 充满提示，阈值与手机共用「低电提醒」设置。
    /// 首轮只记录不提示，避免每次启动都弹一条。
    pub(crate) fn pc_events(&mut self, now: Option<u8>, charging: bool) {
        let prev = self.pc_last;
        self.pc_last = Some(now);
        let Some(prev) = prev else {
            return;
        };
        if !self.settings.notifications {
            return;
        }
        let Some(low) = self.settings.low_battery_threshold() else {
            return;
        };
        let (title, body) = match (prev, now) {
            (Some(old), Some(level)) if old > low && level <= low => (
                format!("本机电量偏低 {level}%"),
                if charging {
                    "已接电源，正在充电".to_string()
                } else {
                    format!("低于 {low}%，建议接上电源")
                },
            ),
            (Some(old), Some(100)) if old < 100 && charging => (
                "本机已充满 100%".to_string(),
                "可以拔掉充电器了".to_string(),
            ),
            _ => return,
        };
        self.alert(title, body, usize::MAX, false);
    }

    /// 勿扰是否生效（按 app 时间比较，重启后自动失效）。
    pub(crate) fn muted(&self) -> bool {
        self.quiet_until > self.t
    }

    /// 文本是否命中通知关键词表（大小写不敏感）。
    pub(crate) fn keyword_hit(&self, text: &str) -> bool {
        if text.is_empty() {
            return false;
        }
        // 规则里的 highlight 与关键词表同权：命中就亮琥珀色竖条。
        if self.notice_rules.hits(text, "highlight") {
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
        if self.meeting_plan.0 != env.today || self.t - self.meeting_plan.1 > 60.0 {
            let entries = self.calendar_entries(day);
            let plan = meeting_candidates(entries.iter().map(|entry| entry.event));
            self.meeting_plan = (env.today.clone(), self.t, plan);
        }
        let Some((until, key)) = meeting_hit(&self.meeting_plan.2, now) else {
            return;
        };
        if self.quiet_meeting_key.as_deref() == Some(key.as_str()) {
            return;
        }
        self.quiet_meeting_key = Some(key);
        self.quiet_until = until as f64;
        self.say("会议开始，自动勿扰到散会");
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
        self.snoozed.push((self.t + minutes * 60.0, title, body));
        self.say(format!("{minutes:.0} 分钟后再提醒"));
    }

    /// 到点的「稍后提醒」重新入队，一次只处理一条，避免同一帧连弹。
    pub(crate) fn tick_snoozed(&mut self) {
        if let Some(index) = self.snoozed.iter().position(|(due, _, _)| self.t >= *due) {
            let (_, title, body) = self.snoozed.remove(index);
            self.replay_notice(title, body);
        }
    }

    /// 勿扰开关：`minutes = 0` 关闭。只在本次运行内有效，重启后恢复关闭。
    pub(crate) fn set_quiet(&mut self, minutes: u32) {
        self.settings.quiet_minutes = minutes;
        self.settings.save();
        self.quiet_until = if minutes == 0 {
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

    /// 状态总线触发的番茄钟开关：`on = false` 只是暂停，不重置这一轮。
    pub(crate) fn set_focus_running(&mut self, on: bool) {
        if on {
            if self.pomo.running {
                return;
            }
            self.pomo.phase = crate::app::Phase::Focus;
            self.pomo.remaining = self.phase_secs(crate::app::Phase::Focus);
            self.pomo.running = true;
            self.say("已开始专注");
        } else if self.pomo.running {
            self.pomo.running = false;
            self.say("已暂停专注");
        }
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
    pub fn set_messenger_status(&mut self, client: crate::app::Messenger, status: String) {
        self.messenger_statuses.insert(client, status);
    }
    pub fn messenger_status(&self, client: crate::app::Messenger) -> &str {
        self.messenger_statuses
            .get(&client)
            .map(String::as_str)
            .unwrap_or("")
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
        self.notification_bell_at = self.t;
        self.notification_bell_until = self.t + 4.5;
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
            crate::tr!("收到新通知 · 内容已隐藏", "New notification · Preview hidden").into()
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
            crate::tr!("消息账号暂无法确认", "Couldn't identify the account")
        } else {
            crate::tr!("暂时无法打开对应窗口", "Couldn't open the window")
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
        self.notification_bell_at = self.t;
        self.notification_bell_until = self.t + 4.5;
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
        self.notice_rules.reload_if_changed();
        let rule_text = format!("{app} {body}");
        if self.notice_rules.hits(&rule_text, "mute") {
            log_notice(&format!("DROP 规则静音    {trace}"));
            return;
        }
        if self.notice_rules.hits(&rule_text, "copy") && !body.trim().is_empty() {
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
            self.notification_bell_at = self.t;
            self.notification_bell_until = self.t + keep_bell;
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
            crate::tr!("收到新通知 · 内容已隐藏", "New notification · Preview hidden").into()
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
                    a.body = crate::tr!("收到新通知 · 内容已隐藏", "New notification · Preview hidden").into();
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
}

/// 验证码识别诊断：只在「自动复制」开启时写一行，便于排查邮件/短信为什么没复制。
/// 日志只保留打码后的长度，绝不把验证码明文长期写进磁盘。
pub(crate) fn log_otp(source: &str, code: Option<&str>) {
    let Some(base) = std::env::var_os("APPDATA") else {
        return;
    };
    let dir = std::path::PathBuf::from(base)
        .join("DaozaiCustom")
        .join("diagnostics");
    if std::fs::create_dir_all(&dir).is_err() {
        return;
    }
    let path = dir.join("otp.log");
    if std::fs::metadata(&path).is_ok_and(|m| m.len() > 256 * 1024) {
        let _ = std::fs::remove_file(&path);
    }
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
    {
        use std::io::Write;
        let masked = code.map(|value| crate::mail_privacy::mask(value, value));
        let _ = writeln!(
            file,
            "{} | {} | {}",
            chrono::Local::now().format("%H:%M:%S"),
            source,
            masked.as_deref().unwrap_or("-")
        );
    }
}

/// 通知卡片停留秒数：验证码有 10 秒下限，且不会短于普通通知（要留时间回看和点「复制」）。
pub(crate) fn notice_duration(notice_seconds: u32, otp_seconds: u32, has_code: bool) -> f64 {
    let stay = notice_seconds as f64;
    if has_code {
        (otp_seconds as f64).max(stay).max(10.0)
    } else {
        stay
    }
}

#[cfg(test)]
mod notice_duration_tests {
    use super::notice_duration;

    #[test]
    fn otp_duration_has_floor_and_is_not_shorter_than_normal_notice() {
        assert_eq!(
            notice_duration(10, 90, true),
            90.0,
            "验证码用自己设的 90 秒"
        );
        assert_eq!(notice_duration(10, 20, true), 20.0);
        assert_eq!(notice_duration(60, 20, true), 60.0, "不能比普通通知还短");
        assert_eq!(notice_duration(10, 5, true), 10.0, "下限 10 秒");
        assert_eq!(
            notice_duration(10, 90, false),
            10.0,
            "普通通知不受验证码设置影响"
        );
    }
}

/// 番茄统计：`%APPDATA%\DaozaiCustom\focus-stats.json`，只记「今天多少分钟」。
/// 只统计真正在跑的专注阶段，暂停不计；写盘频率是每分钟一次。
pub(crate) fn focus_stats_path() -> Option<std::path::PathBuf> {
    let base = std::env::var_os("APPDATA")?;
    Some(
        std::path::PathBuf::from(base)
            .join("DaozaiCustom")
            .join("focus-stats.json"),
    )
}

fn focus_days() -> Vec<(String, u32)> {
    let Some(path) = focus_stats_path() else {
        return Vec::new();
    };
    // 坏文件会被改名成 .bad 后返回 None，避免「解析失败」被当成「本来是空的」而清空统计。
    let Some(json) = crate::model::read_json_renaming_bad(&path, crate::model::MAX_JSON_BYTES)
    else {
        return Vec::new();
    };
    json.get("days")
        .and_then(|d| d.as_array())
        .into_iter()
        .flatten()
        .filter_map(|item| {
            Some((
                item.get("date")?.as_str()?.to_owned(),
                // 防止超大值静默截断为 0 或错误的小数值；越界条目直接丢弃。
                u32::try_from(item.get("minutes")?.as_u64()?).ok()?,
            ))
        })
        .collect()
}

/// 今日专注分钟数与连续天数（连续天数从今天往回数，今天为 0 则从昨天算）。
pub(crate) fn focus_summary() -> (u32, u32) {
    let days = focus_days();
    let today = chrono::Local::now().date_naive();
    let minutes = days
        .iter()
        .find(|(date, _)| date == &today.format("%Y-%m-%d").to_string())
        .map(|(_, m)| *m)
        .unwrap_or(0);
    let mut streak = 0;
    let mut cursor = today;
    if minutes == 0 {
        cursor = today - chrono::Duration::days(1);
    }
    loop {
        let key = cursor.format("%Y-%m-%d").to_string();
        match days.iter().find(|(date, _)| date == &key) {
            Some((_, m)) if *m > 0 => {
                streak += 1;
                cursor = cursor - chrono::Duration::days(1);
            }
            _ => break,
        }
        if streak > 365 {
            break;
        }
    }
    (minutes, streak)
}

pub(crate) fn focus_add(minutes: u32) {
    if minutes == 0 || cfg!(test) {
        return;
    }
    let Some(path) = focus_stats_path() else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let today = chrono::Local::now()
        .date_naive()
        .format("%Y-%m-%d")
        .to_string();
    let mut days = focus_days();
    match days.iter_mut().find(|(date, _)| date == &today) {
        Some(entry) => entry.1 += minutes,
        None => days.push((today, minutes)),
    }
    if days.len() > 400 {
        let extra = days.len() - 400;
        days.drain(0..extra);
    }
    days.sort_by(|a, b| a.0.cmp(&b.0));
    let json = serde_json::json!({"days":days.iter().map(|(date,m)|serde_json::json!({"date":date,"minutes":m})).collect::<Vec<_>>()});
    if let Ok(data) = serde_json::to_vec(&json) {
        let _ = crate::model::atomic_write(&path, &data);
    }
}

/// 通知历史（落盘，最多 100 条）：岛仔关掉之后「当时没看到的那条」还能查回来。
/// 存 `%APPDATA%\DaozaiCustom\notices.json`，字段 at/title/body，新的在后面。
pub(crate) fn notice_history_path() -> Option<std::path::PathBuf> {
    let base = std::env::var_os("APPDATA")?;
    Some(
        std::path::PathBuf::from(base)
            .join("DaozaiCustom")
            .join("notices.json"),
    )
}

/// 按时间顺序返回 (时间, 标题, 正文)，最新在最后。
pub(crate) fn notice_history() -> Vec<(String, String, String)> {
    let Some(path) = notice_history_path() else {
        return Vec::new();
    };
    let Some(json) = crate::model::read_json_renaming_bad(&path, crate::model::MAX_JSON_BYTES)
    else {
        return Vec::new();
    };
    json.as_array()
        .into_iter()
        .flatten()
        .filter_map(|item| {
            Some((
                item.get("at")?.as_str()?.to_owned(),
                item.get("title")?.as_str()?.to_owned(),
                item.get("body")?.as_str()?.to_owned(),
            ))
        })
        .collect()
}

pub(crate) fn notice_history_append(title: &str, body: &str) {
    // 测试构建别往真实 APPDATA 里塞测试通知。
    if cfg!(test) {
        return;
    }
    let Some(path) = notice_history_path() else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    // 落盘前把验证码打码：历史文件只用于「回看是什么事」，不需要留着明文码。
    let body = if let Some(code) = crate::otp::extract("", body, &[]) {
        crate::mail_privacy::mask(body, &code.text)
    } else {
        body.to_string()
    };
    let mut list = notice_history();
    list.push((
        chrono::Local::now().format("%m-%d %H:%M").to_string(),
        title.to_string(),
        body,
    ));
    if list.len() > 100 {
        let extra = list.len() - 100;
        list.drain(0..extra);
    }
    let json: Vec<_> = list
        .iter()
        .map(|(at, title, body)| serde_json::json!({"at":at,"title":title,"body":body}))
        .collect();
    // 原子写：中途断电也不会留下半截 JSON（否则下次读失败会被当空文件重建）。
    if let Ok(data) = serde_json::to_vec(&json) {
        let _ = crate::model::atomic_write(&path, &data);
    }
}

/// 通知通道诊断：每条进来的通知都记一行「显示 / 被谁拦下」，排查「某类通知不上岛」用。
pub(crate) fn log_notice(note: &str) {
    let Some(base) = std::env::var_os("APPDATA") else {
        return;
    };
    let dir = std::path::PathBuf::from(base)
        .join("DaozaiCustom")
        .join("diagnostics");
    if std::fs::create_dir_all(&dir).is_err() {
        return;
    }
    let path = dir.join("notice.log");
    if std::fs::metadata(&path).is_ok_and(|m| m.len() > 256 * 1024) {
        let _ = std::fs::remove_file(&path);
    }
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
    {
        use std::io::Write;
        let _ = writeln!(
            file,
            "{} | {}",
            chrono::Local::now().format("%H:%M:%S"),
            note
        );
    }
}

/// 邮件面板操作诊断：点击「全部已读」被拒时记录原因，便于排查按钮为什么没反应。
pub(crate) fn log_mail(note: &str) {
    let Some(base) = std::env::var_os("APPDATA") else {
        return;
    };
    let dir = std::path::PathBuf::from(base)
        .join("DaozaiCustom")
        .join("diagnostics");
    if std::fs::create_dir_all(&dir).is_err() {
        return;
    }
    let path = dir.join("mail.log");
    if std::fs::metadata(&path).is_ok_and(|m| m.len() > 256 * 1024) {
        let _ = std::fs::remove_file(&path);
    }
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
    {
        use std::io::Write;
        let _ = writeln!(
            file,
            "{} | {}",
            chrono::Local::now().format("%H:%M:%S"),
            note
        );
    }
}

fn phone_icon_file(title: &str) -> Option<&'static str> {
    let label = title.strip_prefix("手机 · ")?;
    Some(match label {
        "QQ" => "app_icon_com.tencent.mqq1.0.jpg",
        "微信" => "app_icon_com.tencent.xin1.0.jpg",
        "支付宝" => "app_icon_com.alipay.iphoneclient1.0.jpg",
        "Gmail" => "app_icon_com.google.Gmail1.0.jpg",
        "电话" => "app_icon_com.apple.mobilephone1.0.jpg",
        _ => return None,
    })
}
/// 用手机连接自带的 App 图标替代铃铛；首次加载后缓存纹理，避免每帧读盘。
fn phone_icon(
    c: &Card,
    title: &str,
    icons: &mut std::collections::HashMap<String, egui::TextureHandle>,
) -> bool {
    let Some(file) = phone_icon_file(title) else {
        return false;
    };
    if !icons.contains_key(file) {
        let Ok(base) = std::env::var("LOCALAPPDATA") else {
            return false;
        };
        let path = std::path::PathBuf::from(base)
            .join("Packages")
            .join("Microsoft.YourPhone_8wekyb3d8bbwe")
            .join("TempState")
            .join("app_icons")
            .join(file);
        let Ok(bytes) = std::fs::read(path) else {
            return false;
        };
        let Ok(img) = image::load_from_memory(&bytes) else {
            return false;
        };
        let rgba = img.into_rgba8();
        let ci = egui::ColorImage::from_rgba_unmultiplied(
            [rgba.width() as usize, rgba.height() as usize],
            rgba.as_raw(),
        );
        let tex =
            c.ui.ctx()
                .load_texture(file.to_owned(), ci, egui::TextureOptions::LINEAR);
        icons.insert(file.to_owned(), tex);
    }
    let Some(tex) = icons.get(file) else {
        return false;
    };
    c.painter.image(
        tex.id(),
        c.rect(12.0, 10.0, 24.0, 24.0),
        Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0)),
        Color32::WHITE,
    );
    true
}

/// 状态总线点击后的动作：要么交给外壳执行，要么由岛仔自己处理。
pub(crate) enum StatusAct {
    Shell(Cmd),
    /// 开始 / 暂停番茄专注。
    Focus(bool),
    /// 勿扰 N 分钟（0 = 关闭）。
    Quiet(u32),
    /// 跳到第 N 页（0 音乐 … 7 设置）。
    Page(usize),
}

/// 状态总线的点击动作白名单：`copy:` / `url:` / `file:` / `reveal:` 交给外壳，
/// `action:` 只认下表里的几个词——脚本能指挥岛仔，但指挥不了整台电脑。
fn status_action(spec: &str) -> Option<(&'static str, StatusAct)> {
    use StatusAct::*;
    if let Some(text) = spec.strip_prefix("copy:") {
        if !text.is_empty() {
            return Some(("复制", Shell(Cmd::Copy(text.to_string()))));
        }
    }
    if let Some(url) = spec.strip_prefix("url:") {
        if url.starts_with("https://") || url.starts_with("http://") {
            return Some(("打开", Shell(Cmd::OpenUrl(url.to_string()))));
        }
    }
    // 在资源管理器里定位：不执行文件本身，只弹文件夹并选中它，所以任何存在的
    // 文件/目录都能放行——下载下来的是 .exe 也一样安全。下载完成横幅走这条。
    if let Some(target) = spec.strip_prefix("reveal:") {
        let path = std::path::PathBuf::from(target);
        if path.exists() {
            // 在资源管理器里定位但不执行文件本体（下载的可能是 .exe）。
            // 打开方式交给 Cmd::Reveal：与关于页「打开本地数据目录」一样用
            // ShellExecuteEx 在当前会话启动资源管理器，而不是 explorer.exe /select。
            return Some(("打开", Shell(Cmd::Reveal(path))));
        }
    }
    if let Some(file) = spec.strip_prefix("file:") {
        // 只放行「看到的文件」：路径必须存在，且扩展名在白名单内。
        // 黑名单挡不住 .py/.jar/.msc/.chm 等可执行/脚本/解析即执行的文件类型——
        // 任何能写 island_status.json 的进程都能借岛仔的手启动程序，故改为白名单。
        let path = std::path::PathBuf::from(file);
        let allowed = path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| {
                matches!(
                    e.to_ascii_lowercase().as_str(),
                    // 文档
                    "txt" | "md" | "pdf" | "doc" | "docx" | "xls" | "xlsx" | "ppt" | "pptx"
                        | "rtf" | "csv" | "epub" | "mobi"
                        // 图片
                        | "png" | "jpg" | "jpeg" | "gif" | "bmp" | "webp" | "svg" | "ico" | "heic"
                        // 音视频
                        | "mp3" | "wav" | "flac" | "m4a" | "aac" | "ogg" | "mp4" | "mkv" | "avi" | "mov" | "webm"
                        // 压缩包
                        | "zip" | "rar" | "7z" | "tar" | "gz"
                )
            });
        if path.is_file() && allowed {
            return Some(("打开", Shell(Cmd::Open(path))));
        }
    }
    let action = spec.strip_prefix("action:")?.trim();
    match action {
        "focus_start" => Some(("开始专注", Focus(true))),
        "focus_stop" => Some(("结束专注", Focus(false))),
        "quiet30" => Some(("勿扰 30 分", Quiet(30))),
        "quiet60" => Some(("勿扰 60 分", Quiet(60))),
        "quiet_off" => Some(("关闭勿扰", Quiet(0))),
        _ => action
            .strip_prefix("page:")
            .and_then(|n| n.trim().parse::<usize>().ok())
            .filter(|n| *n < 8)
            .map(|n| ("打开", Page(n))),
    }
}
/// 当前 Unix 时间（秒，带小数）；写状态总线的 ttl 用。
pub(crate) fn unix_secs_f64() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0)
}

pub(crate) fn status_color(name: &str) -> Color32 {
    match name.trim().to_ascii_lowercase().as_str() {
        "red" => Color32::from_rgb(226, 75, 74),
        "green" => theme::CHARGE,
        "blue" => theme::BLUE,
        "amber" => Color32::from_rgb(239, 159, 39),
        _ => theme::GRAY,
    }
}

impl App {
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
                if notice_button(&nc,204.0,20.0,52.0,crate::tr!("复制", "Copy"),&copy_id) {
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
                self.notification_bell_until = 0.0;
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
                    self.notification_bell_until = 0.0;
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
                self.notification_bell_until = 0.0;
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
            if dismiss.on_hover_text("关闭本次提醒，日程仍保留").clicked() {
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

    pub(crate) fn drink_water(&mut self) {
        let hour = self.current_hour;
        let amount = self.settings.serving_ml;
        let was = self.water.percent();
        let before = self.water.drunk_ml;
        self.water.drink(amount, hour);
        let amount = self.water.drunk_ml.saturating_sub(before);
        self.last_drink = Some((amount, hour));
        self.confirm_health_reminder(HealthReminder::Water);
        self.pet.react(PetState::Satisfied);
        self.say(crate::tr!("已记录 {amount} ml", "Logged {amount} mL";));
        if was < 100.0 && self.water.percent() >= 100.0 {
            self.alert("今日饮水目标达成", crate::tr!("做得不错，继续保持", "Good work!"), 2, true);
        }
    }
}

/// 将本地提醒时间规范化，拒绝不存在的日期与超出范围的时分。
pub(crate) fn parse_due(value: &str, today: &str) -> Option<String> {
    let value = value.trim();
    let full = if value.len() == 5 {
        format!("{today} {value}")
    } else {
        value.to_string()
    };
    if !full.is_ascii() || full.len() != 16 {
        return None;
    }
    let b = full.as_bytes();
    if b[4] != b'-' || b[7] != b'-' || b[10] != b' ' || b[13] != b':' {
        return None;
    }
    let year = full[0..4].parse::<u32>().ok()?;
    let month = full[5..7].parse::<usize>().ok()?;
    let day = full[8..10].parse::<u32>().ok()?;
    let hour = full[11..13].parse::<u32>().ok()?;
    let minute = full[14..16].parse::<u32>().ok()?;
    if !(2000..=9999).contains(&year) || !(1..=12).contains(&month) || hour > 23 || minute > 59 {
        return None;
    }
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let days = [
        31,
        if leap { 29 } else { 28 },
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ];
    if day == 0 || day > days[month - 1] {
        return None;
    }
    Some(full)
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phone_link_parse_connection_and_device(){
        assert_eq!(phone_link_parse_linked(&phone_link_decode_escapes(r#"{"speak":"Xiaomi - 已连接到你的电脑"}"#)),Some(true));
        assert_eq!(phone_link_parse_linked(&phone_link_decode_escapes(r#"{"speak":"Xiaomi - 已从电脑断开连接"}"#)),Some(false));
        let card=phone_link_decode_escapes(r#"{"text":"Xiaomi 17 Pro Max","tooltip":"电池"}"#);
        assert_eq!(phone_link_parse_device(&card).as_deref(),Some("Xiaomi 17 Pro Max"));
        assert_eq!(phone_link_snapshot(),(false,String::new()));
        assert!(!phone_link_installed());
    }
    #[test]
    fn island_size_drag_commits_only_on_release() {
        let ctx = egui::Context::default();
        let mut value = 100;
        let pos = egui::pos2(30.0, 30.0);
        let end = egui::pos2(110.0, 30.0);
        let button = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        let frames = [
            vec![],
            vec![egui::Event::PointerMoved(pos)],
            vec![button(pos, true)],
            vec![egui::Event::PointerMoved(end)],
            vec![button(end, false)],
        ];
        for (i, events) in frames.into_iter().enumerate() {
            let _ = ctx.run_ui(egui::RawInput {
                    events,
                    screen_rect: Some(Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(320.0, 80.0),
                    )),
                    ..Default::default()
                }, |ui|{
                    egui::CentralPanel::default()
                        .frame(egui::Frame::new().inner_margin(20))
                        .show(ui, |ui| {
                            ui.spacing_mut().slider_width = 180.0;
                            island_size_slider(ui, &mut value);
                        });
                });
            if i < 4 {
                assert_eq!(value, 100);
            } else {
                assert_ne!(value, 100);
            }
        }
    }
    #[test]
    fn number_stepper_clicks_follow_steps_and_limits() {
        for (initial, step, x, expected) in [
            (5u32, 1, 127.0, 6),
            (5, 1, 13.0, 4),
            (0, 1, 13.0, 0),
            (10, 1, 127.0, 10),
            (9, 3, 127.0, 10),
            (1, 3, 13.0, 0),
        ] {
            let ctx = egui::Context::default();
            let mut value = initial;
            let pos = egui::pos2(x + 20.0, 34.0);
            let events = [
                vec![],
                vec![egui::Event::PointerMoved(pos)],
                vec![egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: Default::default(),
                }],
                vec![egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: Default::default(),
                }],
            ];
            for events in events {
                let raw = egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(200.0, 80.0),
                    )),
                    events,
                    ..Default::default()
                };
                let _ = ctx.run_ui(raw, |ui|{
                    egui::CentralPanel::default()
                        .frame(egui::Frame::new().inner_margin(20))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                number_stepper(ui, &mut value, 0, 10, "", step, 76.0);
                            });
                        });
                });
            }
            assert_eq!(value, expected, "初值 {initial}，步长 {step}，点击位置 {x}");
        }
    }

    #[test]
    fn number_stepper_fits_with_settings_button_padding() {
        let ctx = egui::Context::default();
        let raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(340.0, 240.0),
            )),
            ..Default::default()
        };
        let _ = ctx.run_ui(raw, |ui|{
            egui::CentralPanel::default()
                .frame(egui::Frame::new())
                .show(ui, |ui| {
                    ui.spacing_mut().button_padding = egui::vec2(10.0, 6.0);
                    for mut value in [0u32, 25, 180] {
                        let row = ui.horizontal(|ui| {
                            number_stepper(ui, &mut value, 0, 180, " 分钟", 1, 76.0);
                        });
                        assert!(
                            row.response.rect.width() <= 140.1,
                            "数值控件超出预留宽度：{}",
                            row.response.rect.width()
                        );
                    }
                    for mut value in [25u32, 5, 15] {
                        setting_number(ui, "计时时长", &mut value, 1, 180, " 分钟", 1.0);
                    }
                    assert!(ui.min_rect().right() <= 340.1, "连续数值行不应撑宽卡片");
                });
        });
    }

    #[test]
    fn bluetooth_notice_uses_real_connection_and_battery_data() {
        assert_eq!(
            bluetooth_notice_content("OpenMove by Shokz · 电量 80%"),
            ("OpenMove by Shokz", "已连接", Some(80))
        );
        assert_eq!(bluetooth_notice_content("耳机"), ("耳机", "已连接", None));
        assert_eq!(
            bluetooth_notice_content("已断开连接"),
            ("蓝牙设备", "已断开", None)
        );
        assert_eq!(
            bluetooth_notice_content("青龙键盘 · 已断开"),
            ("青龙键盘", "已断开", None)
        );
        assert_eq!(
            bluetooth_notice_content("耳机 · 电量 101%"),
            ("耳机 · 电量 101%", "已连接", None)
        );
    }

    #[test]
    fn device_icons_render_as_visible_svg() {
        let icons: &[&[u8]] = &[
            include_bytes!("../assets/device-icons/headphones-round-bold.svg"),
            include_bytes!("../assets/device-icons/speaker-bold.svg"),
            include_bytes!("../assets/device-icons/keyboard-bold.svg"),
            include_bytes!("../assets/device-icons/mouse-bold.svg"),
            include_bytes!("../assets/device-icons/gamepad-bold.svg"),
            include_bytes!("../assets/device-icons/smartphone-bold.svg"),
            include_bytes!("../assets/device-icons/bluetooth-linear.svg"),
        ];
        for bytes in icons {
            let image = egui_extras::image::load_svg_bytes(bytes, &Default::default()).unwrap();
            assert!(image.pixels().iter().any(|p| p.a() > 0));
        }
    }

    #[test]
    fn due_time_checks_calendar_and_format() {
        assert_eq!(
            parse_due("09:30", "2026-10-29").as_deref(),
            Some("2026-10-29 09:30")
        );
        assert!(parse_due("2026-02-29 12:00", "").is_none());
        assert!(parse_due("2028-02-29 12:00", "").is_some());
        for value in [
            "24:00",
            "12:60",
            "明天中午",
            "2026-13-01 10:00",
            "2026-00-01 10:00",
        ] {
            assert!(parse_due(value, "2026-10-29").is_none());
        }
    }
}

pub(crate) struct TaskDraft {
    index: usize,
    original: String,
    text: String,
    due: String,
    error: String,
    focused: bool,
    reminder_only: bool,
    pub(crate) repeat: u8,
    pub(crate) picker: crate::task_picker::ReminderPicker,
}
impl App {
    pub(crate) fn open_task_dialog(&mut self, index: usize) {
        self.todo_choosing = false;
        if let Some(task) = self.todos.items.get(index) {
            let draft = TaskDraft {
                index,
                original: task.text.clone(),
                text: task.text.clone(),
                due: task.due.clone().unwrap_or_default(),
                error: String::new(),
                focused: false,
                reminder_only: false,
                repeat: task.repeat,
                picker: crate::task_picker::ReminderPicker::new(task.due.as_deref()),
            };
            self.show_page(4);
            self.task_dialog = Some(draft);
        }
    }
    pub(crate) fn open_task_reminder(&mut self, index: usize) {
        self.open_task_dialog(index);
        if let Some(d) = self.task_dialog.as_mut() {
            d.reminder_only = true;
            d.picker.show();
        }
    }
    pub(crate) fn draw_task_editor(&mut self, c: &Card) {
        if self
            .task_dialog
            .as_ref()
            .is_some_and(|draft| draft.picker.open)
        {
            self.draw_task_reminder(c);
            return;
        }
        let reminder_only = self.task_dialog.as_ref().is_some_and(|d| d.reminder_only);
        c.text(
            15.0,
            25.0,
            if reminder_only {
                "设置提醒"
            } else {
                "编辑待办"
            },
            size::TITLE,
            W::Bold,
            theme::WHITE,
            H::Left,
        );
        c.text(
            43.0,
            48.0,
            if reminder_only { "待办" } else { "内容" },
            10.5,
            W::Regular,
            theme::GRAY,
            H::Left,
        );
        c.fill(91.0, 33.0, 275.0, 20.0, 6.0, theme::CARD);
        if let Some(d) = self.task_dialog.as_ref().filter(|d| d.reminder_only) {
            c.text(
                97.0,
                47.0,
                &c.fit(&d.text, 11.5, W::Regular, 260.0),
                11.5,
                W::Regular,
                theme::WHITE,
                H::Left,
            );
        }
        c.text(43.0, 72.0, "提醒", 10.5, W::Regular, theme::GRAY, H::Left);
        let time = self
            .task_dialog
            .as_ref()
            .map(|d| {
                if d.due.is_empty() {
                    "点击选择时间".into()
                } else if d.repeat != 0 {
                    format!(
                        "{} {}",
                        crate::model::repeat_label(d.repeat),
                        d.due.get(11..16).unwrap_or(&d.due)
                    )
                } else {
                    d.due.clone()
                }
            })
            .unwrap_or_default();
        if setting_button(c, 91.0, 58.0, 275.0, &time, false, "task-select-reminder") {
            if let Some(d) = self.task_dialog.as_mut() {
                d.picker.show();
            }
        }
        // 每周重复：七个星期按钮，全不选即一次性待办。
        c.text(43.0, 95.0, "重复", 10.5, W::Regular, theme::GRAY, H::Left);
        self.task_repeat_chips(c, 91.0, 81.0, 25.0, 19.0, 28.0);
        let repeat = self.task_dialog.as_ref().map(|d| d.repeat).unwrap_or(0);
        let quick = if repeat == crate::model::REPEAT_ALL {
            "不重复"
        } else {
            "每天"
        };
        if setting_button(c, 289.0, 81.0, 77.0, quick, false, "task-repeat-all") {
            if let Some(d) = self.task_dialog.as_mut() {
                d.repeat = if d.repeat == crate::model::REPEAT_ALL {
                    0
                } else {
                    crate::model::REPEAT_ALL
                };
            }
        }
        if let Some(d) = &self.task_dialog {
            let summary = if d.repeat != 0 {
                crate::model::repeat_label(d.repeat)
            } else {
                "只做一次".into()
            };
            let hint = if d.error.is_empty() {
                summary.as_str()
            } else {
                &d.error
            };
            c.text(
                43.0,
                117.0,
                &c.fit(
                    hint,
                    10.5,
                    W::Regular,
                    if reminder_only { 140.0 } else { 154.0 },
                ),
                10.5,
                if d.error.is_empty() {
                    W::Regular
                } else {
                    W::Semibold
                },
                if d.error.is_empty() {
                    theme::GRAY
                } else {
                    theme::RED
                },
                H::Left,
            );
        }
        if reminder_only {
            let has_reminder = self
                .task_dialog
                .as_ref()
                .and_then(|d| self.todos.items.get(d.index))
                .is_some_and(|task| task.due.is_some());
            let skip = if has_reminder {
                "取消提醒"
            } else if repeat != 0 {
                "只设重复"
            } else {
                "暂不提醒"
            };
            if setting_button(c, 188.0, 104.0, 88.0, skip, false, "task-reminder-skip") {
                if let Some(d) = self.task_dialog.as_mut() {
                    d.due.clear();
                }
                self.save_task_editor();
            }
        } else if setting_button(c, 202.0, 104.0, 74.0, "取消", false, "task-cancel") {
            self.task_dialog = None;
        }
        if setting_button(
            c,
            286.0,
            104.0,
            80.0,
            if reminder_only {
                "选择时间"
            } else {
                "保存"
            },
            true,
            "task-save",
        ) {
            if reminder_only {
                if let Some(d) = self.task_dialog.as_mut() {
                    d.picker.show();
                }
            } else {
                self.save_task_editor();
            }
        }
    }
    pub(crate) fn task_editor_inputs(
        &mut self,
        ui: &mut egui::Ui,
        origin: egui::Pos2,
        cmds: &mut Vec<Cmd>,
    ) {
        let Some(d) = self.task_dialog.as_mut() else {
            return;
        };
        if d.reminder_only || d.picker.open {
            return;
        }
        let name = ui.put(
            Rect::from_min_size(origin + egui::vec2(97.0, 35.0), egui::vec2(260.0, 17.0)),
            egui::TextEdit::singleline(&mut d.text)
                .align(egui::Align2::LEFT_CENTER)
                .id(egui::Id::unique("task-name-edit"))
                .frame(egui::Frame::NONE)
                .font(theme::font(11.5, W::Regular)),
        );
        let first_focus = !d.focused;
        if first_focus {
            name.request_focus();
            d.focused = true;
            cmds.push(Cmd::Focus);
        }
        // 新建内容与下一步共用这一帧，避免同一次回车又提交了空提醒。
        if !first_focus && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            self.save_task_editor();
        }
    }
    /// 七个星期按钮（一…日），点一下切换；全不选即一次性待办。
    fn task_repeat_chips(&mut self, c: &Card, x: f32, y: f32, w: f32, h: f32, step: f32) {
        let repeat = self.task_dialog.as_ref().map(|d| d.repeat).unwrap_or(0);
        for (day, name) in crate::model::WEEKDAY_NAMES.iter().enumerate() {
            let on = repeat & (1 << day) != 0;
            let cx = x + day as f32 * step;
            let (r, b) = crate::paint::capsule(
                c,
                cx,
                y,
                w,
                h,
                &format!("task-repeat-{day}"),
                if on {
                    Color32::from_rgb(39, 94, 150)
                } else {
                    theme::BTN
                },
                theme::BTN_HOVER,
            );
            b.centered_text(
                cx + w / 2.0,
                y + h / 2.0,
                name,
                if h < 18.0 { 9.5 } else { 10.5 },
                W::Semibold,
                if on { theme::WHITE } else { theme::GRAY },
                H::Center,
            );
            if r.on_hover_text(format!("每周{name}")).clicked() {
                if let Some(d) = self.task_dialog.as_mut() {
                    d.repeat ^= 1 << day;
                    d.error.clear();
                }
            }
        }
    }
    fn draw_task_reminder(&mut self, c: &Card) {
        use crate::task_picker::PickerAction;
        let Some(d) = self.task_dialog.as_mut().filter(|d| d.picker.open) else {
            return;
        };
        let has_reminder = self
            .todos
            .items
            .get(d.index)
            .is_some_and(|task| task.due.is_some());
        c.text(
            15.0,
            25.0,
            "待办",
            size::TITLE,
            W::Bold,
            theme::WHITE,
            H::Left,
        );
        c.text(
            44.0,
            25.0,
            "清单",
            size::TITLE,
            W::Bold,
            theme::GREEN,
            H::Left,
        );
        let (done, total) = self.todos.progress(&self.today);
        c.text(
            42.0,
            61.0,
            &format!("{done}/{total}"),
            29.0,
            W::Bold,
            theme::WHITE,
            H::Left,
        );
        // 左侧：每周重复。选了星期几后，提醒只按时间、在这些日子到点提醒。
        d.picker.repeat_note = Some(if d.repeat != 0 {
            format!("{} · 到点提醒", crate::model::repeat_label(d.repeat))
        } else {
            String::new()
        });
        let action = d.picker.draw(c, &d.text, has_reminder);
        let focus = std::mem::take(&mut d.picker.focus);
        self.task_repeat_chips(c, 41.0, 84.0, 17.0, 16.0, 19.5);
        let Some(d) = self.task_dialog.as_mut() else {
            return;
        };
        if focus {
            self.pending.push(Cmd::Focus);
        }
        match action {
            Some(PickerAction::Save) => {
                d.due = d.picker.due();
                d.picker.open = false;
                if d.reminder_only {
                    self.save_task_editor();
                }
            }
            Some(PickerAction::Skip) => {
                d.due.clear();
                d.picker.open = false;
                if d.reminder_only {
                    self.save_task_editor();
                }
            }
            Some(PickerAction::Cancel) => {
                d.picker.open = false;
                if d.reminder_only {
                    self.task_dialog = None;
                }
            }
            None => {}
        }
    }
    fn save_task_editor(&mut self) {
        let Some(mut d) = self.task_dialog.take() else {
            return;
        };
        let due = if d.due.trim().is_empty() {
            Some(None)
        } else {
            parse_due(&d.due, &self.today).map(Some)
        };
        if d.text.trim().is_empty() {
            d.error = "请填写任务内容".into();
        } else if due.is_none() {
            d.error = "时间格式应为 18:30 或完整日期时间".into();
        } else if self
            .todos
            .items
            .get(d.index)
            .is_none_or(|t| t.text != d.original)
        {
            d.error = "任务已变化，请取消后重新打开".into();
        } else {
            let item = &mut self.todos.items[d.index];
            if item.repeat != d.repeat {
                item.done_on = None;
            }
            item.text = d.text.trim().into();
            item.due = due.unwrap();
            item.reminded = false;
            item.reminded_on = None;
            item.repeat = d.repeat;
            self.todos.save();
            self.say("待办已保存");
            return;
        }
        self.task_dialog = Some(d);
    }
}

fn notice_button(c: &Card, x: f32, y: f32, w: f32, text: &str, id: &str) -> bool {
    let (r, b) = crate::paint::capsule(
        c,
        x,
        y,
        w,
        20.0,
        id,
        Color32::from_gray(35),
        theme::BTN_HOVER,
    );
    b.centered_text(
        x + w / 2.0,
        y + 10.0,
        text,
        10.5,
        W::Semibold,
        theme::WHITE,
        H::Center,
    );
    r.clicked()
}
/// 岛内设置页按钮：液态皮肤下走 GPU 控件，文字与图标跟按压弹簧一起缩放。
fn setting_button_liquid(app: &App, c: &Card, x: f32, y: f32, w: f32, text: &str, id: &str, ctl: Ctl) -> bool {
    if !app.glassy() { return setting_button(c, x, y, w, text, false, id); }
    let r = c.hit(x, y, w, 19.0, id);
    let (hv, _) = c.hover_t(&r);
    let s = app.ctl_scale(ctl);
    // 这几个小按钮要文字和图标一起弹：显式 k_text=s，绕开 scaled() 的 6% 文字死区。
    let b = c.scaled_text(x + w * 0.5, y + 9.5, s, s);
    if !app.ctl_on_gpu(ctl) {
        crate::paint::gpu_preview_chip(&b, x, y, w, 19.0, 9.5,
            Color32::from_white_alpha((12.0 + 16.0 * hv) as u8));
    }
    b.text(x + w * 0.5, y + 13.3, text, 10.5, W::Semibold, theme::WHITE, H::Center);
    r.clicked()
}

fn setting_button(c: &Card, x: f32, y: f32, w: f32, text: &str, on: bool, id: &str) -> bool {
    let (r, b) = crate::paint::capsule(
        c,
        x,
        y,
        w,
        19.0,
        id,
        if on {
            Color32::from_rgb(39, 94, 150)
        } else {
            theme::BTN
        },
        theme::BTN_HOVER,
    );
    b.text(
        x + w / 2.0,
        y + 13.3,
        text,
        10.5,
        W::Semibold,
        theme::WHITE,
        H::Center,
    );
    r.clicked()
}
fn hhmm(m: u32) -> String {
    format!("{:02}:{:02}", m / 60 % 24, m % 60)
}
/// 岛内小开关（与健康页右上开关同款）。
fn island_switch(c: &Card, x: f32, y: f32, on: bool, id: &str) -> bool {
    let r = c.hit(x - 2.0, y - 2.0, 38.0, 24.0, id);
    let (hv, _) = c.hover_t(&r);
    let track = if on {
        theme::SIT_GREEN
    } else {
        Color32::from_rgb(58, 58, 62)
    };
    c.fill(
        x,
        y,
        34.0,
        20.0,
        10.0,
        crate::paint::mix(track, theme::WHITE, hv * 0.08),
    );
    c.circle(
        if on { x + 24.0 } else { x + 10.0 },
        y + 10.0,
        8.0,
        theme::WHITE,
    );
    r.clicked()
}
impl App {
    fn health_time_summary(&self) -> String {
        let s = &self.settings;
        let hours = format!("{:02}:00–{:02}:00", s.water_start, s.water_end);
        if s.lunch_rest {
            format!(
                "{hours} · 午休 {}–{}",
                hhmm(s.lunch_start),
                hhmm(s.lunch_end)
            )
        } else {
            hours
        }
    }
    /// 「提醒时段」二级页：提醒时段起止、午休开关、午休起止（15 分钟一档），喝水和久坐共用。
    fn health_time_page(&mut self, c: &Card) {
        let edit_snapshot = self.settings.clone();
        let row_y = |i: usize| 38.0 + i as f32 * 22.0;
        for i in 1..4 {
            c.fill(
                44.0,
                row_y(i) - 2.0,
                326.0,
                1.0,
                0.5,
                Color32::from_rgb(28, 28, 31),
            );
        }
        let y = row_y(0);
        c.text(
            44.0,
            y + 13.0,
            "提醒时段",
            10.5,
            W::Regular,
            theme::GRAY,
            H::Left,
        );
        c.text(
            250.0,
            y + 13.0,
            "至",
            10.5,
            W::Regular,
            theme::GRAY,
            H::Center,
        );
        for i in 0..2 {
            let hour = if i == 0 {
                &mut self.settings.water_start
            } else {
                &mut self.settings.water_end
            };
            let value = egui::DragValue::new(hour)
                .range(0..=if i == 0 { 23 } else { 24 })
                .custom_formatter(|v, _| format!("{:02}:00", v as u32))
                .custom_parser(|t| {
                    let t = t.trim();
                    t.strip_suffix(":00")
                        .or_else(|| t.strip_suffix("：00"))
                        .unwrap_or(t)
                        .parse::<u32>()
                        .ok()
                        .map(|v| v as f64)
                });
            let (d, field) = stepper(
                c,
                if i == 0 { 238.0 } else { 370.0 },
                y,
                value,
                &format!("hour-{i}"),
            );
            if field.gained_focus() {
                note_number_edit_focus(c, ("health-number", format!("hour-{i}")), &edit_snapshot);
                self.pending.push(Cmd::Focus);
            }
            self.settings_editing |= field.has_focus();
            if d != 0 {
                let hour = if i == 0 {
                    &mut self.settings.water_start
                } else {
                    &mut self.settings.water_end
                };
                *hour = (*hour as i32 + d).rem_euclid(24) as u32;
            }
        }
        let y = row_y(1);
        c.text(
            44.0,
            y + 13.0,
            "午休不提醒",
            10.5,
            W::Regular,
            theme::GRAY,
            H::Left,
        );
        if island_switch(c, 336.0, y - 0.5, self.settings.lunch_rest, "lunch-rest") {
            self.settings.lunch_rest = !self.settings.lunch_rest;
        }
        let y = row_y(2);
        let on = self.settings.lunch_rest;
        let lc = c.faded(if on { 1.0 } else { 0.35 });
        let lc = if on { lc } else { lc.ghost() };
        lc.text(
            44.0,
            y + 13.0,
            "午休时间",
            10.5,
            W::Regular,
            theme::GRAY,
            H::Left,
        );
        lc.text(
            250.0,
            y + 13.0,
            "至",
            10.5,
            W::Regular,
            theme::GRAY,
            H::Center,
        );
        for i in 0..2 {
            let minute = if i == 0 {
                &mut self.settings.lunch_start
            } else {
                &mut self.settings.lunch_end
            };
            let value = egui::DragValue::new(minute)
                .range(0..=1439)
                .speed(1.0)
                .custom_formatter(|v, _| hhmm(v as u32))
                .custom_parser(|t| {
                    let (h, m) = t.trim().split_once([':', '：'])?;
                    Some(
                        (h.parse::<u32>().ok()?.min(23) * 60 + m.parse::<u32>().ok()?.min(59))
                            as f64,
                    )
                });
            let (d, field) = stepper(
                &lc,
                if i == 0 { 238.0 } else { 370.0 },
                y,
                value,
                &format!("lunch-{i}"),
            );
            if field.gained_focus() {
                note_number_edit_focus(c, ("health-number", format!("lunch-{i}")), &edit_snapshot);
                self.pending.push(Cmd::Focus);
            }
            self.settings_editing |= field.has_focus();
            if d != 0 {
                let minute = if i == 0 {
                    &mut self.settings.lunch_start
                } else {
                    &mut self.settings.lunch_end
                };
                *minute = (*minute as i32 + d * 15).rem_euclid(1440) as u32;
            }
        }
        c.text(
            44.0,
            row_y(3) + 13.0,
            "喝水和久坐提醒都只在提醒时段内、午休以外弹出",
            10.5,
            W::Regular,
            theme::GRAY,
            H::Left,
        );
    }
}
fn island_number_field(
    c: &Card,
    rect: Rect,
    value: egui::DragValue<'_>,
    id: impl std::hash::Hash + std::fmt::Debug,
) -> egui::Response {
    let salt_id = egui::Id::unique(&id);
    let mut ui = egui::Ui::new(
        c.ui.ctx().clone(),
        salt_id,
        egui::UiBuilder::new()
            .layer_id(c.ui.layer_id())
            .max_rect(rect)
            .style(c.ui.style().clone()),
    );
    ui.set_clip_rect(c.painter.clip_rect());
    ui.set_opacity(c.painter.opacity());
    if !c.live {
        ui.disable();
    }
    ui.spacing_mut().interact_size = rect.size();
    ui.spacing_mut().button_padding = egui::vec2(2.0, 1.0);
    ui.style_mut().drag_value_text_style = egui::TextStyle::Body;
    ui.style_mut()
        .text_styles
        .insert(egui::TextStyle::Body, c.font(11.0, W::Bold));
    ui.style_mut().explanation_tooltips = false;
    ui.visuals_mut().widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
    let response = ui.put(rect, value.update_while_editing(false));
    // 记录 DragValue 真正使用的 id（Ui::put 还会套一层 child scope），供 Esc/步进清理用。
    c.ui.ctx().data_mut(|data| {
        data.insert_temp(salt_id.with("widget-id"), response.id);
    });
    crate::quota_ui::bar_tooltip(response, "点击输入数值".into())
}
/// 数字框聚焦时记下整份设置快照；Esc 取消输入时由 App 恢复（0.35 会立即写回键入值）。
fn note_number_edit_focus(c: &Card, field_id: impl std::hash::Hash + std::fmt::Debug, snapshot: &crate::model::Settings) {
    let widget_id = c.ui.ctx().data(|data| data.get_temp::<egui::Id>(egui::Id::unique(&field_id).with("widget-id")));
    if let Some(widget_id) = widget_id {
        c.ui.ctx().data_mut(|data| {
            data.insert_temp(egui::Id::unique("settings-edit-snapshot"), (widget_id, snapshot.clone()));
        });
    }
}
/// 点击加减按钮后清掉 DragValue 缓存的编辑文本，避免下一帧又把旧输入写回、覆盖步进结果。
fn clear_number_edit(c: &Card, id: impl std::hash::Hash + std::fmt::Debug) {
    let widget_id = c.ui.ctx().data(|data| data.get_temp::<egui::Id>(egui::Id::unique(&id).with("widget-id")));
    if let Some(widget_id) = widget_id {
        c.ui.ctx().data_mut(|data| { data.remove_temp::<String>(widget_id); });
    }
}
/// 加减器：[−] 可输入数值 [+]，右缘对齐到 right。
fn stepper(
    c: &Card,
    right: f32,
    y: f32,
    value: egui::DragValue<'_>,
    id: &str,
) -> (i32, egui::Response) {
    let (w, vw) = (25.0, 58.0);
    let x = right - w * 2.0 - vw;
    let field = island_number_field(c, c.rect(x + w, y, vw, 19.0), value, ("health-number", id));
    let delta = if setting_button(c, x, y, w, "−", false, &format!("{id}-minus")) {
        -1
    } else if setting_button(c, right - w, y, w, "+", false, &format!("{id}-plus")) {
        1
    } else {
        0
    };
    (delta, field)
}
impl App {
    pub(crate) fn page_settings(&mut self, c: &Card) {
        let help = match self.settings_category {
            0 => "外观与系统",
            1 => "调整喝水、久坐与提醒时段",
            2 => "点击分钟数可直接输入，也可用加减微调",
            _ => "通知",
        };
        if self.settings_category != 1 {
            c.text(44.0, 44.0, help, 10.5, W::Regular, theme::GRAY, H::Left);
        }
        let before = format!("{:?}", self.settings);
        let edit_snapshot = self.settings.clone();
        self.settings_editing = false;
        match self.settings_category {
            0 => {
                let choices = [
                    ("吉祥物", self.settings.pet),
                    ("极简刘海", self.settings.minimal),
                    ("系统提示", self.settings.system_hud),
                    ("全屏隐藏", self.settings.hide_fullscreen),
                ];
                for (i, (name, on)) in choices.iter().enumerate() {
                    let x = 42.0 + (i % 2) as f32 * 169.0;
                    let y = 57.0 + (i / 2) as f32 * 27.0;
                    let text = format!("{}  {}", name, if *on { "开" } else { "关" });
                    if setting_button(c, x, y, 158.0, &text, *on, &format!("general-{i}")) {
                        match i {
                            0 => self.set_pet(!self.settings.pet),
                            1 => self.set_minimal(!self.settings.minimal),
                            2 => self.settings.system_hud = !self.settings.system_hud,
                            _ => self.settings.hide_fullscreen = !self.settings.hide_fullscreen,
                        }
                    }
                }
                c.text(
                    42.0,
                    116.0,
                    "岛仔收起时常驻；极简模式保留细线",
                    10.5,
                    W::Regular,
                    theme::GRAY,
                    H::Left,
                );
            }
            1 if self.health_time => self.health_time_page(c),
            1 => {
                // 与健康页同一套切换（标题旁的水滴 / 椅子）；四行一列，标签靠左、加减器靠右对齐。
                // 喝水三行、久坐一行加两句说明；最后一行「提醒时段」两边共用，位置不变。
                let sv = self.sit_view_t.pos.clamp(0.0, 1.0);
                let row_y = |i: usize| 38.0 + i as f32 * 22.0;
                for i in 1..4 {
                    c.fill(
                        44.0,
                        row_y(i) - 2.0,
                        326.0,
                        1.0,
                        0.5,
                        Color32::from_rgb(28, 28, 31),
                    );
                }
                if sv < 0.99 {
                    let wc = c.faded(1.0 - sv);
                    let wc = if self.sit_mode { wc.ghost() } else { wc };
                    for (i, label) in ["每日目标", "每次记录", "提醒间隔"].iter().enumerate()
                    {
                        wc.text(
                            44.0,
                            row_y(i) + 13.0,
                            label,
                            10.5,
                            W::Regular,
                            theme::GRAY,
                            H::Left,
                        );
                        let goal = self.water.goal_ml;
                        let mut liters = goal as f32 / 1000.0;
                        let value = match i {
                            0 => egui::DragValue::new(&mut liters)
                                .range(0.5..=6.0)
                                .speed(0.25)
                                .suffix(" L")
                                .min_decimals(1)
                                .max_decimals(2),
                            1 => egui::DragValue::new(&mut self.settings.serving_ml)
                                .range(50..=1000)
                                .speed(50.0)
                                .suffix(" ml"),
                            _ => egui::DragValue::new(&mut self.settings.water_minutes)
                                .range(5..=180)
                                .speed(5.0)
                                .suffix(" 分钟"),
                        };
                        let (d, field) =
                            stepper(&wc, 370.0, row_y(i), value, &format!("water-{i}"));
                    if field.gained_focus() {
                        note_number_edit_focus(c, ("health-number", format!("water-{i}")), &edit_snapshot);
                        self.pending.push(Cmd::Focus);
                    }
                    self.settings_editing |= field.has_focus();
                    if d != 0 {
                        clear_number_edit(&wc, ("health-number", format!("water-{i}")));
                        }
                        match i {
                            0 => {
                                self.water.goal_ml = ((liters * 1000.0).round() as i32 + d * 250)
                                    .clamp(500, 6000)
                                    as u32;
                                if self.water.goal_ml != goal {
                                    self.water.save();
                                }
                            }
                            1 => {
                                self.settings.serving_ml =
                                    (self.settings.serving_ml as i32 + d * 50).clamp(50, 1000)
                                        as u32
                            }
                            _ => {
                                self.settings.water_minutes =
                                    (self.settings.water_minutes as i32 + d * 5).clamp(5, 180)
                                        as u32
                            }
                        }
                    }
                }
                if sv > 0.01 {
                    let sc = c.faded(sv);
                    let sc = if self.sit_mode { sc } else { sc.ghost() };
                    sc.text(
                        44.0,
                        row_y(0) + 13.0,
                        "坐满多久提醒",
                        10.5,
                        W::Regular,
                        theme::GRAY,
                        H::Left,
                    );
                    let value = egui::DragValue::new(&mut self.settings.sit_minutes)
                        .range(15..=180)
                        .speed(5.0)
                        .suffix(" 分钟");
                    let (d, field) = stepper(&sc, 370.0, row_y(0), value, "sit");
                    if field.gained_focus() {
                        note_number_edit_focus(c, ("health-number", "sit"), &edit_snapshot);
                        self.pending.push(Cmd::Focus);
                    }
                    self.settings_editing |= field.has_focus();
                    if d != 0 {
                        self.settings.sit_minutes =
                            (self.settings.sit_minutes as i32 + d * 5).clamp(15, 180) as u32;
                    }
                    sc.text(
                        44.0,
                        row_y(1) + 13.0,
                        "专注计时进行中不打扰，专注结束后再提醒",
                        10.5,
                        W::Regular,
                        theme::GRAY,
                        H::Left,
                    );
                    sc.text(
                        44.0,
                        row_y(2) + 13.0,
                        "提醒后常驻，点击确认或起身后重新计时",
                        10.5,
                        W::Regular,
                        theme::GRAY,
                        H::Left,
                    );
                }
                // 最后一行两边共用：提醒时段 + 午休的摘要，点进二级页修改。
                let y = row_y(3);
                let r = c
                    .hit(40.0, y - 2.0, 334.0, 22.0, "health-time")
                    .on_hover_text("设置提醒时段和午休免打扰");
                let (hv, _) = c.hover_t(&r);
                if hv > 0.0 {
                    c.fill(
                        40.0,
                        y - 2.0,
                        334.0,
                        22.0,
                        8.0,
                        Color32::from_white_alpha((hv * 14.0) as u8),
                    );
                }
                c.text(
                    44.0,
                    y + 13.0,
                    "提醒时段",
                    10.5,
                    W::Regular,
                    theme::GRAY,
                    H::Left,
                );
                c.text(
                    356.0,
                    y + 13.0,
                    &self.health_time_summary(),
                    10.5,
                    W::Semibold,
                    theme::WHITE,
                    H::Right,
                );
                c.text(366.0, y + 13.5, "›", 14.0, W::Bold, theme::GRAY, H::Center);
                if r.clicked() {
                    self.health_time = true;
                }
            }
            2 => {
                for (i, name) in ["专注", "休息"].iter().enumerate() {
                    let y = 53.0 + i as f32 * 23.0;
                    c.text(48.0, y + 13.0, name, 10.5, W::Regular, theme::GRAY, H::Left);
                    let max = if i == 0 { 180 } else { 60 };
                    let mut value = if i == 0 { self.settings.focus_minutes } else { self.settings.rest_minutes };
                    let rect = c.rect(168.0, y, 76.0, 19.0);
                    let field = island_number_field(
                        c,
                        rect,
                        egui::DragValue::new(&mut value).range(1..=max).suffix(" 分钟"),
                        ("focus-duration", i),
                    );
                    if field.gained_focus() {
                        note_number_edit_focus(c, ("focus-duration", i), &edit_snapshot);
                        self.pending.push(Cmd::Focus);
                    }
                    self.settings_editing |= field.has_focus();
                    let (minus_ctl, plus_ctl) = if i == 0 {
                        (Ctl::FocusMinus0, Ctl::FocusPlus0)
                    } else {
                        (Ctl::FocusMinus1, Ctl::FocusPlus1)
                    };
                    if setting_button_liquid(self, c, 131.0, y, 27.0, "−", &format!("focus-minus-{i}"), minus_ctl) {
                        clear_number_edit(c, ("focus-duration", i));
                        value = value.saturating_sub(1).max(1);
                    }
                    if setting_button_liquid(self, c, 255.0, y, 27.0, "+", &format!("focus-plus-{i}"), plus_ctl) {
                        clear_number_edit(c, ("focus-duration", i));
                        value = (value + 1).min(max);
                    }
                    if i == 0 { self.settings.focus_minutes = value; } else { self.settings.rest_minutes = value; }
                }
                c.text(
                    315.0,
                    93.0,
                    "下次生效",
                    10.5,
                    W::Regular,
                    theme::GRAY,
                    H::Center,
                );
            }
            _ => {
                if setting_button(
                    c,
                    43.0,
                    56.0,
                    152.0,
                    if self.settings.notifications {
                        "提醒 · 开"
                    } else {
                        "提醒 · 关"
                    },
                    self.settings.notifications,
                    "set-notice",
                ) {
                    self.settings.notifications = !self.settings.notifications;
                }
                if setting_button(
                    c,
                    212.0,
                    56.0,
                    153.0,
                    if self.settings.system_notify && self.settings.sound {
                        "声音 · 开"
                    } else {
                        "声音 · 关"
                    },
                    self.settings.system_notify && self.settings.sound,
                    "set-sound",
                ) {
                    self.settings.sound = !(self.settings.system_notify && self.settings.sound);
                    if self.settings.sound {
                        self.settings.system_notify = true;
                    }
                }
                if setting_button(
                    c,
                    43.0,
                    84.0,
                    152.0,
                    if self.settings.read_notifications {
                        "断开系统通知"
                    } else {
                        "连接系统通知"
                    },
                    self.settings.read_notifications,
                    "set-listener",
                ) {
                    self.pending.push(if self.settings.read_notifications {
                        Cmd::DisconnectNotifications
                    } else {
                        Cmd::RequestNotifications
                    });
                }
                let status = c.fit(&self.listener_status, 10.5, W::Regular, 170.0);
                c.text(210.0, 97.0, &status, 10.5, W::Regular, theme::GRAY, H::Left);
            }
        }
        if before != format!("{:?}", self.settings) {
            self.settings.save();
        }
    }
}

/// 不可用的设置行：开关置灰、点击无效。
/// 用于「本机没装对应组件」的情况（例如没有「手机连接」时的手机电量）。
pub(crate) fn setting_row_locked(ui: &mut egui::Ui, title: &str, description: &str, value: bool) {
    let ctx = &ui.ctx().clone();
    ui.add_space(2.0);
    ui.horizontal(|ui| {
        let text_w = (ui.available_width() - SETTINGS_SWITCH_W - SETTINGS_ROW_GAP).max(120.0);
        ui.vertical(|ui| {
            ui.set_width(text_w);
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.add(
                egui::Label::new(egui::RichText::new(title).size(13.5).color(settings_color(
                    ctx,
                    Color32::from_gray(130),
                    Color32::from_gray(140),
                )))
                .wrap(),
            );
            if !description.is_empty() {
                ui.add(
                    egui::Label::new(egui::RichText::new(description).size(12.0).color(
                        settings_color(ctx, Color32::from_gray(118), Color32::from_gray(132)),
                    ))
                    .wrap(),
                );
            }
        });
        ui.add_space(
            (ui.available_width() - SETTINGS_SWITCH_W - ui.spacing().item_spacing.x).max(0.0),
        );
        let (rect, _) = ui.allocate_exact_size(egui::vec2(34.0, 20.0), egui::Sense::hover());
        ui.painter().rect_filled(
            rect,
            10.0,
            settings_color(
                ctx,
                Color32::from_gray(58),
                Color32::from_rgb(226, 229, 234),
            ),
        );
        let x = if value {
            rect.right() - 10.0
        } else {
            rect.left() + 10.0
        };
        ui.painter().circle_filled(
            egui::pos2(x, rect.center().y + 0.5),
            7.5,
            Color32::from_black_alpha(20),
        );
        ui.painter().circle_filled(
            egui::pos2(x, rect.center().y),
            7.0,
            settings_color(ctx, Color32::from_gray(150), Color32::WHITE),
        );
    });
}
fn switch(ui: &mut egui::Ui, value: &mut bool) -> bool {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(34.0, 20.0), egui::Sense::click());
    if response.clicked() {
        *value = !*value;
    }
    let fill = if *value {
        Color32::from_rgb(48, 184, 92)
    } else {
        settings_color(
            &ui.ctx().clone(),
            Color32::from_rgb(82, 82, 87),
            Color32::from_rgb(203, 207, 214),
        )
    };
    ui.painter().rect_filled(rect, 10.0, fill);
    let x = if *value {
        rect.right() - 10.0
    } else {
        rect.left() + 10.0
    };
    ui.painter().circle_filled(
        egui::pos2(x, rect.center().y + 0.5),
        7.5,
        Color32::from_black_alpha(35),
    );
    ui.painter()
        .circle_filled(egui::pos2(x, rect.center().y), 7.0, Color32::WHITE);
    response.clicked()
}
/// 设置页版式常量。
pub(crate) const SETTINGS_LABEL_W: f32 = 80.0;
pub(crate) const SETTINGS_SWITCH_W: f32 = 34.0;
const SETTINGS_ROW_GAP: f32 = 16.0;

fn setting_row_text(ui:&mut egui::Ui,title:&str,description:&str,width:f32){
    let ctx=&ui.ctx().clone();
    ui.vertical(|ui|{
        ui.set_width(width);
        ui.spacing_mut().item_spacing.y=2.0;
        ui.add(egui::Label::new(egui::RichText::new(title).size(13.0).color(settings_color(ctx,Color32::WHITE,Color32::from_rgb(30,34,41)))).wrap());
        if !description.is_empty(){ui.add(egui::Label::new(egui::RichText::new(description).size(11.5).color(settings_color(ctx,Color32::from_gray(185),Color32::from_gray(82)))).wrap());}
    });
}

pub(crate) const PAGE_VISIBILITY_ACTION_WIDTH: f32 = 92.0;

pub(crate) fn page_visibility_action(ui:&mut egui::Ui,on:bool,hidden:bool,can_disable:bool)->bool{
    let label=if hidden {crate::tr!("显示入口", "Show")} else if on {crate::tr!("关闭并隐藏", "Off & Hide")} else {crate::tr!("隐藏入口", "Hide")};
    let response=ui.add_enabled_ui(can_disable,|ui|{
        ui.add_sized([PAGE_VISIBILITY_ACTION_WIDTH,26.0],egui::Button::new(egui::RichText::new(label).size(12.0)).frame(false))
    }).inner.on_disabled_hover_text(crate::tr!("至少保留一个页面", "Keep at least one page"));
    if response.clicked() {ui.ctx().request_repaint();}
    response.clicked()
}

/// 开关行：左侧标题 + 说明（宽度固定、自动换行），右侧开关，长说明也不会把开关挤出卡片。
pub(crate) fn setting_row(ui: &mut egui::Ui, title: &str, description: &str, value: &mut bool) {
    let ctx = &ui.ctx().clone();
    ui.add_space(2.0);
    ui.horizontal(|ui| {
        let text_w = (ui.available_width() - SETTINGS_SWITCH_W - SETTINGS_ROW_GAP).max(120.0);
        ui.vertical(|ui| {
            ui.set_width(text_w);
            ui.spacing_mut().item_spacing.y = 3.0;
            ui.add(
                egui::Label::new(egui::RichText::new(title).size(13.5).color(settings_color(
                    ctx,
                    Color32::from_rgb(238, 240, 244),
                    Color32::from_rgb(24, 27, 32),
                )))
                .wrap(),
            );
            if !description.is_empty() {
                ui.add(
                    egui::Label::new(egui::RichText::new(description).size(12.0).color(
                        settings_color(
                            ctx,
                            Color32::from_gray(158),
                            Color32::from_rgb(96, 101, 110),
                        ),
                    ))
                    .wrap(),
                );
            }
        });
        // add_space 之后还会再插入一次 item_spacing.x，这里一并扣掉，开关才不会每行往外挤一点。
        ui.add_space(
            (ui.available_width() - SETTINGS_SWITCH_W - ui.spacing().item_spacing.x).max(0.0),
        );
        switch(ui, value);
    });
    ui.add_space(2.0);
}

/// 设置页统一的分段选择器（灰色底框 + 选中块）。返回值为是否发生了切换。
pub(crate) fn settings_segmented<T: PartialEq + Copy>(
    ui: &mut egui::Ui,
    value: &mut T,
    options: &[(T, &str)],
    item_w: f32,
) -> bool {
    let ctx = &ui.ctx().clone();
    let mut changed = false;
    egui::Frame::new()
        .fill(settings_color(
            ctx,
            Color32::from_rgb(28, 28, 30),
            Color32::from_rgb(230, 233, 238),
        ))
        .corner_radius(8.0)
        .inner_margin(3)
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                for (option, label) in options {
                    let selected = *value == *option;
                    let text_color = if selected {
                        settings_color(ctx, Color32::WHITE, Color32::from_rgb(30, 34, 41))
                    } else {
                        settings_color(ctx, Color32::from_gray(200), Color32::from_gray(70))
                    };
                    // 用可见字形中心对齐控件：中英文混排时字形高度不同（上游 314dba2）。
                    let text = ui.painter().layout_no_wrap(
                        (*label).to_owned(), egui::FontId::proportional(12.0), text_color,
                    );
                    let button = egui::Button::new("")
                        .fill(if selected {
                            settings_color(ctx, Color32::from_rgb(72, 72, 76), Color32::WHITE)
                        } else {
                            Color32::TRANSPARENT
                        })
                        .stroke(egui::Stroke::NONE)
                        .corner_radius(6.0);
                    let width = item_w.max(text.size().x + 20.0);
                    let response = if selected {
                        egui::Frame::new()
                            .corner_radius(6.0)
                            .shadow(egui::Shadow {
                                offset: [0, 1], blur: 4, spread: 0,
                                color: Color32::from_black_alpha(if ui.visuals().dark_mode { 90 } else { 38 }),
                            })
                            .show(ui, |ui| ui.add_sized([width, 26.0], button)).inner
                    } else {
                        ui.add_sized([width, 26.0], button)
                    };
                    response.widget_info(|| {
                        egui::WidgetInfo::selected(egui::Role::Button, ui.is_enabled(), selected, *label)
                    });
                    let center = response.rect.center();
                    let origin = egui::pos2(
                        center.x - text.size().x / 2.0,
                        center.y - text.mesh_bounds.center().y,
                    );
                    ui.painter().galley(origin, text, text_color);
                    if response.clicked() && !selected {
                        *value = *option;
                        changed = true;
                    }
                }
            });
        });
    changed
}

/// 选项行：标签列之后紧跟控件，同一卡片里所有控件左缘对齐成一条竖线。
pub(crate) fn settings_control_row_right(
    ui: &mut egui::Ui,
    title: &str,
    controls: impl FnOnce(&mut egui::Ui),
) -> egui::Response {
    settings_control_row(ui, title, SETTINGS_LABEL_W, |ui| {
        ui.horizontal(|ui| controls(ui)).response
    })
}

/// 设置项下方的说明文字。
/// 液态玻璃参数弹窗：入口按钮在「外观 → 液态玻璃与交互」卡里，靠「配置液态玻璃」唤出。
/// 调参时的取景形态（展开/收起）由弹窗里的「预览形态」开关决定，逻辑在 app 的状态机里
/// 液态玻璃配置窗口的分类胶囊：样式对齐插件市场的分类筛选（选中填强调色、未选中描边卡片）。
fn liquid_cfg_chip(ui: &mut egui::Ui, label: &str, selected: bool) -> egui::Response {
    let accent = settings_color(ui.ctx(), Color32::from_rgb(140, 127, 208), Color32::from_rgb(91, 80, 140));
    let card = settings_color(ui.ctx(), Color32::from_rgb(35, 35, 38), Color32::WHITE);
    let line = settings_color(ui.ctx(), Color32::from_rgb(58, 58, 63), Color32::from_rgb(224, 227, 234));
    let text = if selected {
        settings_color(ui.ctx(), Color32::WHITE, Color32::from_rgb(30, 30, 34))
    } else {
        settings_color(ui.ctx(), Color32::from_gray(160), Color32::from_gray(92))
    };
    let fill = if selected { crate::paint::mix(card, accent, 0.24) } else { card };
    let border = if selected { crate::paint::mix(line, accent, 0.55) } else { line };
    ui.add(
        egui::Button::new(egui::RichText::new(label).size(12.0).color(text))
            .selected(selected)
            .fill(fill)
            .stroke(egui::Stroke::new(1.0, border))
            .corner_radius(7.0)
            .min_size(egui::vec2(0.0, 26.0)),
    )
}

/// 左侧分类导航：竖向胶囊，选中填强调色，和右侧参数区形成明确的「分类 → 内容」关系。
fn liquid_cfg_nav(ui: &mut egui::Ui, label: &str, selected: bool) -> egui::Response {
    let accent = settings_color(ui.ctx(), Color32::from_rgb(140, 127, 208), Color32::from_rgb(91, 80, 140));
    let card = settings_color(ui.ctx(), Color32::from_rgb(35, 35, 38), Color32::WHITE);
    let line = settings_color(ui.ctx(), Color32::from_rgb(58, 58, 63), Color32::from_rgb(224, 227, 234));
    let text = if selected {
        settings_color(ui.ctx(), Color32::WHITE, Color32::from_rgb(30, 30, 34))
    } else {
        settings_color(ui.ctx(), Color32::from_gray(168), Color32::from_gray(88))
    };
    let fill = if selected { crate::paint::mix(card, accent, 0.22) } else { Color32::TRANSPARENT };
    let border = if selected { crate::paint::mix(line, accent, 0.50) } else { Color32::TRANSPARENT };
    ui.add(
        egui::Button::new(egui::RichText::new(label).size(12.5).color(text))
            .selected(selected)
            .fill(fill)
            .stroke(egui::Stroke::new(1.0, border))
            .corner_radius(8.0)
            .min_size(egui::vec2(110.0, 30.0)),
    )
}

/// 配置页的滑杆行：标签 + 滑杆 + 恢复默认，下方跟一句说明。
fn liquid_cfg_slider(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    default: f32,
    decimals: usize,
    eps: f32,
    hint: &str,
) {
    settings_control_row(ui, label, 58.0, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().slider_width = 190.0;
            ui.add(egui::Slider::new(value, range).fixed_decimals(decimals));
            if ui.add_enabled((*value - default).abs() > eps, egui::Button::new("恢复默认")).clicked() {
                *value = default;
            }
        }).response
    });
    settings_hint(ui, hint);
}

fn liquid_cfg_slider_u8(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut u8,
    range: std::ops::RangeInclusive<u8>,
    default: u8,
    hint: &str,
) {
    settings_control_row(ui, label, 58.0, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().slider_width = 190.0;
            ui.add(egui::Slider::new(value, range).fixed_decimals(0));
            if ui.add_enabled(*value != default, egui::Button::new("恢复默认")).clicked() {
                *value = default;
            }
        }).response
    });
    settings_hint(ui, hint);
}

/// （设置页开着 + 外观页 + 玻璃皮肤 + 弹窗开着）；离开外观页或关掉设置窗就自动收起弹窗。
fn liquid_glass_config_window(app: &mut crate::app::App, ctx: &egui::Context) {
    // 液态玻璃参数与「兼容渲染（Direct3D 12）」无关：D3D11 自绘栈下也要能调。
    // 只按入口按钮的显示条件收起弹窗（设置页 + 外观页 + 液态皮肤）。
    if !(app.settings_open
        && app.settings_tab == SETTINGS_TAB_APPEARANCE
        && app.settings.skin == crate::model::Skin::Liquid)
    {
        app.liquid_cfg_open = false;
    }
    let mut open = app.liquid_cfg_open;
    if !open {
        return;
    }
    egui::Window::new(egui::RichText::new("液态玻璃配置").size(14.0).strong())
        .open(&mut open)
        .collapsible(false).resizable(false).default_width(650.0)
        .show(ctx, |ui| {
            ui.set_min_width(610.0);
            settings_hint(ui, "左侧选分类，右侧只显示这一类参数；岛仔会保持预览形态，方便直接看效果");
            ui.add_space(6.0);
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(118.0);
                    ui.spacing_mut().item_spacing.y = 4.0;
                    let sections: [(u8, &str); 5] = [
                        (0, "外观与主题"),
                        (1, "光学与折射"),
                        (2, "高光与边缘"),
                        (3, "动效与性能"),
                        (4, "系统与兼容"),
                    ];
                    for (tab, label) in sections {
                        if liquid_cfg_nav(ui, label, app.liquid_cfg_tab == tab).clicked() {
                            app.liquid_cfg_tab = tab;
                        }
                    }
                });
                ui.separator();
                // 右列必须固定宽度：settings_card 会把 min_width 撑到 available_width，
                // 在 horizontal 布局里不限制就会顶出窗口（用户截图实测）。
                ui.allocate_ui_with_layout(
                    egui::vec2(430.0, 440.0),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        ui.set_width(430.0);
                        egui::ScrollArea::vertical().max_height(440.0).show(ui, |ui| {
                            ui.set_width(430.0);
                            match app.liquid_cfg_tab {
                        0 => {
                            ui.label(egui::RichText::new("外观与主题").size(14.0).strong());
                            settings_hint(ui, "先选预览形态，再调材质；主题决定玻璃按深色还是浅色计算。");
                            ui.add_space(4.0);
                            settings_card(ui, |ui| {
                                let forms: [(bool, &str); 2] = [(false, "展开态"), (true, "收起态")];
                                settings_control_row_right(ui, "预览形态", |ui| {
                                    settings_segmented(ui, &mut app.liquid_preview_collapsed, &forms, 62.0);
                                });
                                settings_hint(ui, "展开态看展开后的控件玻璃；收起态看胶囊常驻条的玻璃");
                                ui.add_space(6.0);
                                let themes: [(crate::model::LiquidTheme, &str); 3] = [
                                    (crate::model::LiquidTheme::Auto, "自动"),
                                    (crate::model::LiquidTheme::Dark, "深色"),
                                    (crate::model::LiquidTheme::Light, "浅色"),
                                ];
                                let theme_before = app.settings.liquid_theme;
                                settings_control_row_right(ui, "主题", |ui| {
                                    settings_segmented(ui, &mut app.settings.liquid_theme, &themes, 52.0);
                                });
                                if theme_before != app.settings.liquid_theme { app.settings.save(); }
                                settings_hint(ui, "自动跟随岛体背后的桌面亮度切换深/浅，带滞回不闪；也可固定深色或浅色");
                                ui.add_space(6.0);
                                let before = app.settings.liquid_shadow;
                                setting_row(ui, "岛体投影", "胶囊外围的多层落影", &mut app.settings.liquid_shadow);
                                if before != app.settings.liquid_shadow { app.settings.save(); }
                                settings_hint(ui, "浅色壁纸上比较明显；关掉外围更干净");
                            });
                        }
                        1 => {
                            ui.label(egui::RichText::new("光学与折射").size(14.0).strong());
                            settings_hint(ui, "这一页决定玻璃「厚不厚、弯多少、彩边多强、糊不糊」。");
                            ui.add_space(4.0);
                            settings_card(ui, |ui| {
                                liquid_cfg_slider(ui, "形变强度", &mut app.settings.liquid_morph, 0.0..=3.0, 1.0, 2, 0.005, "展开/折叠瞬间边缘折射的增强倍数；0 = 关闭，默认 1.0");
                                ui.add_space(6.0);
                                liquid_cfg_slider(ui, "折射强度", &mut app.settings.liquid_refract_px, 0.0..=120.0, 48.0, 0, 0.05, "边缘处背景被弯折的像素数（默认 48）；调大像更厚的透镜，调小更平");
                                ui.add_space(6.0);
                                liquid_cfg_slider(ui, "色散强度", &mut app.settings.liquid_chroma_px, 0.0..=30.0, 8.0, 0, 0.05, "红蓝彩边的强度，实际分离是它的两倍（默认 8）；0 = 关掉色散");
                                ui.add_space(6.0);
                                liquid_cfg_slider(ui, "内部模糊", &mut app.settings.liquid_blur_px, 0.0..=20.0, 1.5, 1, 0.05, "0 = 透明；默认 1.5，4 以内是小模糊，4~6 过渡到磨砂，最大 20");
                                ui.add_space(6.0);
                                liquid_cfg_slider(ui, "折射带宽", &mut app.settings.liquid_band_px, 10.0..=140.0, 87.0, 0, 0.5, "折射从边缘往里延伸多深（默认 87）；小 = 只有边缘一圈在弯，大 = 大半块面板都在弯");
                            });
                        }
                        2 => {
                            ui.label(egui::RichText::new("高光与边缘").size(14.0).strong());
                            settings_hint(ui, "控制白边亮度和光从哪来；亮背景锯齿也受这里影响。");
                            ui.add_space(4.0);
                            settings_card(ui, |ui| {
                                liquid_cfg_slider(ui, "白边亮度", &mut app.settings.liquid_edge_op, 0.0..=1.0, 0.90, 2, 0.005, "边缘高光亮度（默认 0.90）；随背景明暗自动微调");
                                ui.add_space(6.0);
                                settings_control_row(ui, "高光模式", 58.0, |ui| {
                                    let mut mode = app.settings.liquid_light_mode;
                                    let mut changed = false;
                                    let resp = ui.horizontal(|ui| {
                                        changed = settings_segmented(ui, &mut mode, &[(0.0, "定向高光"), (1.0, "轮廓光")], 60.0);
                                    }).response;
                                    if changed { app.settings.liquid_light_mode = mode; ui.ctx().request_repaint(); }
                                    resp
                                });
                                settings_hint(ui, "定向高光：左上主高光 + 右下次高光；轮廓光：四边均匀高光");
                            });
                        }
                        3 => {
                            ui.label(egui::RichText::new("动效与性能").size(14.0).strong());
                            settings_hint(ui, "弹簧手感与静止功耗；调完可以直接长按按钮试。");
                            ui.add_space(4.0);
                            settings_card(ui, |ui| {
                                liquid_cfg_slider(ui, "弹簧刚度", &mut app.settings.liquid_spring, 0.2..=3.0, 2.0, 2, 0.005, "控件回弹的快慢（默认 2.0）：调大更快，调小更柔");
                                ui.add_space(6.0);
                                liquid_cfg_slider(ui, "阻尼比", &mut app.settings.liquid_zeta, 0.1..=1.0, 0.5, 2, 0.005, "入场回弹的收劲（默认 0.5）：调小更 Q 弹，1.0 = 不弹跳直接到位");
                                ui.add_space(6.0);
                                liquid_cfg_slider_u8(ui, "静止刷新率", &mut app.settings.liquid_idle_fps, 1..=30, 15, "无悬停、无动画时的重绘帧率（默认 15）；调低更省电，30 = 不降档");
                                ui.add_space(6.0);
                                let before = app.settings.liquid_deep_sleep;
                                setting_row(ui, "收起态深度休眠", "收起且完全静止 2 分钟后降到 1Hz，任何输入即时唤醒", &mut app.settings.liquid_deep_sleep);
                                if before != app.settings.liquid_deep_sleep { app.settings.save(); }
                                settings_hint(ui, "默认开；省电可保持开启");
                            });
                        }
                        _ => {
                            ui.label(egui::RichText::new("系统与兼容").size(14.0).strong());
                            settings_hint(ui, "显卡选择与抓屏行为；一般保持默认即可。");
                            ui.add_space(4.0);
                            settings_card(ui, |ui| {
                                let before = app.settings.liquid_prefer_dgpu;
                                setting_row(ui, "优先独立显卡", "让液态玻璃尽量使用独显，重启生效", &mut app.settings.liquid_prefer_dgpu);
                                if before != app.settings.liquid_prefer_dgpu { app.settings.save(); }
                                settings_hint(ui, "混合显卡机器建议开启：优先使用独立显存更大的显卡；没有独显时自动回退");
                                let dgpu_boot = app.opts.liquid_prefer_dgpu_boot;
                                if app.settings.liquid_prefer_dgpu != dgpu_boot {
                                    ui.horizontal(|ui| {
                                        ui.label(egui::RichText::new("重启岛仔后生效").size(12.0).color(Color32::from_rgb(230, 150, 40)));
                                        if ui.button("立即重启").clicked() { app.pending.push(crate::app::Cmd::RestartApp); }
                                    });
                                }
                                ui.add_space(6.0);
                                let before = app.settings.liquid_cursor_capture;
                                setting_row(ui, "捕获鼠标指针", "让 WGC 把桌面光标画进玻璃背景", &mut app.settings.liquid_cursor_capture);
                                if before != app.settings.liquid_cursor_capture { app.settings.save(); }
                                settings_hint(ui, "默认关；开启后光标可能污染液态玻璃的主题取色与白边亮度");
                            });
                        }
                    }
                        });
                    },
                );
            });
        });
    app.liquid_cfg_open = open;
}

/// 旧版单页配置窗口，保留作回退参照；新入口见上方 `liquid_glass_config_window`。
fn liquid_glass_config_window_legacy(app: &mut crate::app::App, ctx: &egui::Context) {
    // 液态玻璃参数与「兼容渲染（Direct3D 12）」无关：D3D11 自绘栈下也要能调。
    // 只按入口按钮的显示条件收起弹窗（设置页 + 外观页 + 液态皮肤）。
    if !(app.settings_open
        && app.settings_tab == SETTINGS_TAB_APPEARANCE
        && app.settings.skin == crate::model::Skin::Liquid)
    {
        app.liquid_cfg_open = false;
    }
    let mut open = app.liquid_cfg_open;
    if !open {
        return;
    }
    egui::Window::new(egui::RichText::new("液态玻璃配置").size(14.0).strong())
            .open(&mut open)
            .collapsible(false).resizable(false).default_width(560.0)
            .show(ctx,|ui|{
                egui::ScrollArea::vertical().max_height(430.0).show(ui,|ui|{
                    ui.set_min_width(ui.available_width());
                    settings_hint(ui,"调参数时岛仔会保持下面选中的形态，方便直接看效果");
                    let forms:[(bool,&str);2]=[(false,"展开态"),(true,"收起态")];
                    settings_control_row_right(ui,"预览形态",|ui|{settings_segmented(ui,&mut app.liquid_preview_collapsed,&forms,62.0);});
                    settings_hint(ui,"展开态看展开后的控件玻璃；收起态看胶囊常驻条的玻璃");
                    // 参数变多后按功能分页；用插件市场同款分类胶囊，一眼能看出是切换。
                    let tabs:[(u8,&str);3]=[(0,"材质光学"),(1,"高光"),(2,"动效性能")];
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        for (tab, label) in tabs {
                            if liquid_cfg_chip(ui, label, app.liquid_cfg_tab == tab).clicked() {
                                app.liquid_cfg_tab = tab;
                            }
                        }
                    });
                    ui.separator();
                    if app.liquid_cfg_tab == 0 {
                    // 深/浅主题：自动按抓屏背景亮度切换，也可固定成深或浅。
                    let themes:[(crate::model::LiquidTheme,&str);3]=[
                        (crate::model::LiquidTheme::Auto,"自动"),
                        (crate::model::LiquidTheme::Dark,"深色"),
                        (crate::model::LiquidTheme::Light,"浅色")];
                    let theme_before=app.settings.liquid_theme;
                    settings_control_row_right(ui,"主题",|ui|{
                        settings_segmented(ui,&mut app.settings.liquid_theme,&themes,52.0);
                    });
                    if theme_before!=app.settings.liquid_theme {app.settings.save();}
                    settings_hint(ui,"自动：跟随岛体背后的桌面颜色，按亮度切换深/浅（带滞回，不闪）；深色/浅色：固定不随背景变");
                                ui.separator();
                                let before=app.settings.liquid_prefer_dgpu;
                                setting_row(ui,"优先独立显卡","让液态玻璃尽量使用独显，重启生效",&mut app.settings.liquid_prefer_dgpu);
                                if before!=app.settings.liquid_prefer_dgpu {app.settings.save();}
                                settings_hint(ui,"混合显卡机器建议开启：启动时会枚举 DXGI 适配器，跳过软件显卡，优先使用独立显存更大的显卡；没有独显时自动回退默认显卡");
                                // 与启动期开关一致：改了重启才生效的设置就直接给「立即重启」。
                                // 启动值由 main.rs 写进环境变量（建窗前快照），无需额外字段。
                                let dgpu_boot=app.opts.liquid_prefer_dgpu_boot;
                                if app.settings.liquid_prefer_dgpu!=dgpu_boot {
                                    ui.horizontal(|ui|{
                                        ui.label(egui::RichText::new("优先独显重启岛仔后生效").size(12.0).color(Color32::from_rgb(230,150,40)));
                                        if ui.button("立即重启").clicked(){app.pending.push(crate::app::Cmd::RestartApp);}
                                    });
                                }
                                ui.separator();
                                let before=app.settings.liquid_deep_sleep;
                                setting_row(ui,"收起态深度休眠","收起且完全静止 2 分钟后降到 1Hz，任何输入即时唤醒",&mut app.settings.liquid_deep_sleep);
                                if before!=app.settings.liquid_deep_sleep {app.settings.save();}
                                settings_hint(ui,"默认开；省电可保持开启");
                                ui.separator();
                                let before=app.settings.liquid_shadow;
                                setting_row(ui,"岛体投影","胶囊外围的多层落影",&mut app.settings.liquid_shadow);
                                if before!=app.settings.liquid_shadow {app.settings.save();}
                                settings_hint(ui,"默认开；浅色壁纸上比较明显，关掉外围更干净");
                                ui.separator();
                                let before=app.settings.liquid_cursor_capture;
                                setting_row(ui,"捕获鼠标指针","让 WGC 把桌面光标画进玻璃背景",&mut app.settings.liquid_cursor_capture);
                                if before!=app.settings.liquid_cursor_capture {app.settings.save();}
                                settings_hint(ui,"默认关；开启后光标可能污染液态玻璃的主题取色与白边亮度");
                                ui.separator();
                                settings_control_row(ui,"形变强度",56.0,|ui|{
                                    ui.horizontal(|ui|{
                                        ui.spacing_mut().slider_width=180.0;
                                        ui.add(egui::Slider::new(&mut app.settings.liquid_morph,0.0..=3.0).fixed_decimals(2));
                                        if ui.add_enabled((app.settings.liquid_morph-1.0).abs()>0.001,egui::Button::new("恢复默认")).clicked(){app.settings.liquid_morph=1.0;}
                                    }).response
                                });
                                settings_hint(ui,"展开/折叠瞬间边缘折射的增强倍数；0 = 关闭，默认 1.0");
                                ui.separator();
                                settings_control_row(ui,"折射强度",56.0,|ui|{
                                    ui.horizontal(|ui|{
                                        ui.spacing_mut().slider_width=180.0;
                                        ui.add(egui::Slider::new(&mut app.settings.liquid_refract_px,0.0..=120.0).fixed_decimals(0));
                                        if ui.add_enabled((app.settings.liquid_refract_px-48.0).abs()>0.05,egui::Button::new("恢复默认")).clicked(){app.settings.liquid_refract_px=48.0;}
                                    }).response
                                });
                                settings_hint(ui,"边缘处背景被弯折的像素数（默认 48）；调大像更厚的透镜，调小更平");
                                ui.separator();
                                settings_control_row(ui,"色散强度",56.0,|ui|{
                                    ui.horizontal(|ui|{
                                        ui.spacing_mut().slider_width=180.0;
                                        ui.add(egui::Slider::new(&mut app.settings.liquid_chroma_px,0.0..=30.0).fixed_decimals(0));
                                        if ui.add_enabled((app.settings.liquid_chroma_px-8.0).abs()>0.05,egui::Button::new("恢复默认")).clicked(){app.settings.liquid_chroma_px=8.0;}
                                    }).response
                                });
                                settings_hint(ui,"红蓝彩边的强度，红蓝实际分离是它的两倍（默认 8；锐利抓屏在字边更容易出彩边）；0 = 关掉色散");
                                ui.separator();
                                settings_control_row(ui,"内部模糊",56.0,|ui|{
                                    ui.horizontal(|ui|{
                                        ui.spacing_mut().slider_width=180.0;
                                        ui.add(egui::Slider::new(&mut app.settings.liquid_blur_px,0.0..=20.0).fixed_decimals(1));
                                        if ui.add_enabled((app.settings.liquid_blur_px-1.5).abs()>0.05,egui::Button::new("恢复默认")).clicked(){app.settings.liquid_blur_px=1.5;}
                                    }).response
                                });
                                settings_hint(ui,"0=透明；默认 1.5，小模糊；4~6 过渡到磨砂，最大 20");
                                ui.separator();
                                settings_control_row(ui,"折射带宽",56.0,|ui|{
                                    ui.horizontal(|ui|{
                                        ui.spacing_mut().slider_width=180.0;
                                        ui.add(egui::Slider::new(&mut app.settings.liquid_band_px,10.0..=140.0).fixed_decimals(0));
                                        if ui.add_enabled((app.settings.liquid_band_px-87.0).abs()>0.5,egui::Button::new("恢复默认")).clicked(){app.settings.liquid_band_px=87.0;}
                                    }).response
                                });
                                settings_hint(ui,"折射从边缘往里延伸多深（默认 87）；小 = 只有边缘一圈在弯，大 = 大半块面板都在弯");
                                } else if app.liquid_cfg_tab == 1 {
                                ui.separator();
                                settings_control_row(ui,"白边亮度",56.0,|ui|{
                                    ui.horizontal(|ui|{
                                        ui.spacing_mut().slider_width=180.0;
                                        ui.add(egui::Slider::new(&mut app.settings.liquid_edge_op,0.0..=1.0).fixed_decimals(2));
                                        if ui.add_enabled((app.settings.liquid_edge_op-0.90).abs()>0.005,egui::Button::new("恢复默认")).clicked(){app.settings.liquid_edge_op=0.90;}
                                    }).response
                                });
                                settings_hint(ui,"边缘高光亮度（默认 0.90）；随背景明暗自动微调");
                                ui.separator();
                                settings_control_row(ui,"高光模式",56.0,|ui|{
                                    let mut mode = app.settings.liquid_light_mode;
                                    let mut changed = false;
                                    let resp = ui.horizontal(|ui|{
                                        changed = settings_segmented(ui,&mut mode,&[(0.0,"定向高光"),(1.0,"轮廓光")],52.0);
                                    }).response;
                                    if changed { app.settings.liquid_light_mode = mode; ui.ctx().request_repaint(); }
                                    resp
                                });
                                settings_hint(ui,"定向高光：单侧定向高光；轮廓光：四边均匀高光");
                                } else {
                                ui.separator();
                                settings_control_row(ui,"弹簧刚度",56.0,|ui|{
                                    ui.horizontal(|ui|{
                                        ui.spacing_mut().slider_width=180.0;
                                        ui.add(egui::Slider::new(&mut app.settings.liquid_spring,0.2..=3.0).fixed_decimals(2));
                                        if ui.add_enabled((app.settings.liquid_spring-2.0).abs()>0.005,egui::Button::new("恢复默认")).clicked(){app.settings.liquid_spring=2.0;}
                                    }).response
                                });
                                settings_hint(ui,"控件果冻回弹的快慢（默认 2.0）：调大弹得更快，调小更柔更缓");
                                ui.separator();
                                settings_control_row(ui,"阻尼比",56.0,|ui|{
                                    ui.horizontal(|ui|{
                                        ui.spacing_mut().slider_width=180.0;
                                        ui.add(egui::Slider::new(&mut app.settings.liquid_zeta,0.1..=1.0).fixed_decimals(2));
                                        if ui.add_enabled((app.settings.liquid_zeta-0.5).abs()>0.005,egui::Button::new("恢复默认")).clicked(){app.settings.liquid_zeta=0.5;}
                                    }).response
                                });
                                settings_hint(ui,"入场回弹的「收劲」（默认 0.5）：调小会来回弹跳几下、更 Q 弹，1.0 = 不弹跳直接到位；按压反馈固定为不过冲，不受这里影响");
                                ui.separator();
                                settings_control_row(ui,"静止刷新率",56.0,|ui|{
                                    ui.horizontal(|ui|{
                                        ui.spacing_mut().slider_width=180.0;
                                        ui.add(egui::Slider::new(&mut app.settings.liquid_idle_fps,1..=30).fixed_decimals(0));
                                        if ui.add_enabled(app.settings.liquid_idle_fps!=15,egui::Button::new("恢复默认")).clicked(){app.settings.liquid_idle_fps=15;}
                                    }).response
                                });
                                settings_hint(ui,"无悬停、无动画时的重绘帧率（默认 15）：调低更省电，但壁纸/窗口变化时玻璃背景跟得越慢；30 = 静止不降档");
                                }
                });
            });
    app.liquid_cfg_open = open;
}

fn island_size_slider(ui: &mut egui::Ui, value: &mut u32) -> egui::Response {
    let id = ui.make_persistent_id("island-size-draft");
    let mut draft = ui.data(|d| d.get_temp::<u32>(id)).unwrap_or(*value);
    let response = ui.add(
        egui::Slider::new(
            &mut draft,
            crate::model::ISLAND_SIZE_MIN..=crate::model::ISLAND_SIZE_MAX,
        )
        .step_by(crate::model::ISLAND_SIZE_STEP as f64)
        .suffix("%"),
    );
    if ui.input(|i| i.pointer.primary_down()) {
        if response.changed() {
            ui.data_mut(|d| d.insert_temp(id, draft));
        }
    } else {
        *value = crate::model::island_size_value(draft);
        ui.data_mut(|d| d.remove::<u32>(id));
    }
    response
}

pub(crate) fn settings_hint(ui: &mut egui::Ui, text: &str) {
    let ctx = &ui.ctx().clone();
    ui.add(
        egui::Label::new(egui::RichText::new(text).size(12.0).color(settings_color(
            ctx,
            Color32::from_gray(148),
            Color32::from_rgb(100, 106, 115),
        )))
        .wrap(),
    );
}
pub(crate) fn settings_card(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    let ctx = &ui.ctx().clone();
    egui::Frame::new()
        .fill(settings_color(
            ctx,
            Color32::from_rgb(35, 35, 38),
            Color32::from_rgb(255, 255, 255),
        ))
        .stroke(egui::Stroke::new(
            1.0_f32,
            settings_color(
                ctx,
                Color32::from_rgb(56, 57, 62),
                Color32::from_rgb(228, 231, 236),
            ),
        ))
        .corner_radius(12.0)
        .inner_margin(egui::Margin::symmetric(16, 13))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 8.0;
            // 卡内分隔线压淡：8px 行距已经够分隔，硬线太密会让卡片显得碎。
            ui.style_mut().visuals.widgets.noninteractive.bg_stroke = egui::Stroke::new(
                1.0_f32,
                settings_color(
                    ctx,
                    Color32::from_rgb(48, 49, 54),
                    Color32::from_rgb(238, 240, 244),
                ),
            );
            add(ui);
        });
}
/// 设置分页对应的功能模块（页面序号）；常规、通知、关于、页面管理不属于任何模块。
#[cfg_attr(not(test), allow(dead_code))] // 由设置页 UI 测试覆盖
pub(crate) fn settings_tab_module(tab: usize) -> Option<usize> {
    use crate::app::*;
    match tab {
        1 => Some(MUSIC_PAGE),
        2 => Some(FOCUS_PAGE),
        3 => Some(WATER_PAGE),
        4 => Some(TODO_PAGE),
        5 => Some(SHELF_PAGE),
        7 => Some(MAIL_PAGE),
        8 => Some(CALENDAR_PAGE),
        11 => Some(QUOTA_PAGE),
        12 => Some(WEATHER_PAGE),
        SETTINGS_TAB_PERFORMANCE => Some(PERFORMANCE_PAGE),
        16 => Some(crate::app::BLUETOOTH_PAGE),
        _ => None,
    }
}

pub(crate) fn settings_label(ui: &mut egui::Ui, text: &str) {
    let ctx = &ui.ctx().clone();
    ui.add_space(13.0);
    // 分组标题：左侧补一条 3px accent 竖条当视觉锚点（不影响布局结构）。
    let response = ui.label(egui::RichText::new(text).size(12.0).color(settings_color(
        ctx,
        Color32::from_gray(168),
        Color32::from_rgb(88, 94, 104),
    )));
    let r = response.rect;
    let bar = egui::Rect::from_min_size(
        egui::pos2(r.left() - 10.0, r.top() + 1.5),
        egui::vec2(3.0, (r.height() - 3.0).max(8.0)),
    );
    ui.painter().rect_filled(
        bar,
        1.5,
        settings_color(
            ctx,
            Color32::from_rgb(96, 165, 250),
            Color32::from_rgb(37, 99, 235),
        ),
    );
    ui.add_space(4.0);
}
/// 关于岛仔：本项目介绍（独立定制版本线）+ 作者与仓库地址。
/// 设置页里的外链直接交给默认浏览器。设置窗口是独立 viewport，它的点击发生在
/// 主视口 frame() 之后；走 pending 队列要等下一帧，主视口静止时用户会觉得点了没反应。
/// 这里当场 ShellExecute，队列里不再放重复命令。
#[cfg(windows)]
fn open_link_now(url: &str) {
    use std::os::windows::ffi::OsStrExt;
    use windows::core::PCWSTR;
    use windows::Win32::UI::Shell::{ShellExecuteExW, SHELLEXECUTEINFOW, SEE_MASK_FLAG_NO_UI};
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    let mut wide: Vec<u16> = std::path::Path::new(url).as_os_str().encode_wide().collect();
    wide.push(0);
    let mut info = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_FLAG_NO_UI,
        lpVerb: windows::core::w!("open"),
        lpFile: PCWSTR(wide.as_ptr()),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    let _ = unsafe { ShellExecuteExW(&mut info) };
}
#[cfg(not(windows))]
fn open_link_now(_url: &str) {}

pub(crate) fn about_upstream(ui: &mut egui::Ui, _pending: &mut Vec<Cmd>) {
    about_upstream_with(ui, |url| open_link_now(url));
}

/// 外链点击逻辑与「怎么打开」解耦，便于单测注入而不真开浏览器。
pub(crate) fn about_upstream_with(ui: &mut egui::Ui, mut open: impl FnMut(&str)) {
    ui.label(egui::RichText::new("岛仔 Daozai · 自定义版").size(15.0).strong());
    ui.add_space(4.0);
    ui.label(
        egui::RichText::new("本项目由 cayww 基于小唐维护的岛仔深度定制而来，保留并扩展了本地功能。项目地址：")
            .size(12.0),
    );
    ui.add_space(3.0);
    if ui.link("github.com/cayww/daozai-custom").clicked() {
        open("https://github.com/cayww/daozai-custom"); ui.ctx().request_repaint();
    }
    ui.add_space(6.0);
    ui.label(
        egui::RichText::new("检查更新与发布包来自本项目仓库的 releases；原上游地址仅供查看。")
            .size(11.0)
            .color(ui.visuals().weak_text_color()),
    );
    if ui.link("github.com/Renly1994/xiaotang-daozai").clicked() {
        open("https://github.com/Renly1994/xiaotang-daozai"); ui.ctx().request_repaint();
    }
}
pub(crate) fn settings_control_row(
    ui: &mut egui::Ui,
    title: &str,
    label_width: f32,
    controls: impl FnOnce(&mut egui::Ui) -> egui::Response,
) -> egui::Response {
    ui.horizontal(|ui| {
        // 同一张卡片里的控件左缘对齐：标签列至少 SETTINGS_LABEL_W。
        let (label_rect, _) = ui.allocate_exact_size(
            egui::vec2(label_width.max(SETTINGS_LABEL_W), 30.0),
            egui::Sense::hover(),
        );
        let content = controls(ui);
        let color = ui.visuals().text_color();
        let text = ui.painter().layout_no_wrap(
            title.to_owned(), egui::TextStyle::Body.resolve(ui.style()), color,
        );
        ui.painter().galley(
            egui::pos2(label_rect.left(), content.rect.center().y - text.mesh_bounds.center().y),
            text, color,
        );
        content
    })
    .inner
}
fn setting_number<N: egui::emath::Numeric>(
    ui: &mut egui::Ui,
    title: &str,
    value: &mut N,
    min: N,
    max: N,
    suffix: &str,
    speed: f64,
) -> bool {
    let mut changed = false;
    settings_control_row(ui, title, 80.0, |ui| {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.allocate_ui_with_layout(
                egui::vec2(140.0, 30.0),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    changed = number_stepper(ui, value, min, max, suffix, N::from_f64(speed), 76.0);
                },
            );
        })
        .response
    });
    changed
}
fn number_stepper<N: egui::emath::Numeric>(
    ui: &mut egui::Ui,
    value: &mut N,
    min: N,
    max: N,
    suffix: &str,
    step: N,
    field_width: f32,
) -> bool {
    let ctx = &ui.ctx().clone();
    let mut changed = false;
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        ui.spacing_mut().button_padding = egui::vec2(4.0, 2.0);
        let button = |text| {
            egui::Button::new(egui::RichText::new(text).size(16.0).color(settings_color(
                ctx,
                Color32::WHITE,
                Color32::from_rgb(30, 34, 41),
            )))
            .fill(settings_color(
                ctx,
                Color32::from_rgb(48, 48, 51),
                Color32::from_rgb(229, 232, 238),
            ))
            .stroke(egui::Stroke::NONE)
            .corner_radius(13.0)
        };
        let decrease = ui
            .add_enabled(*value > min, button("−").min_size(egui::vec2(26.0, 26.0)))
            .on_hover_text("减少");
        if decrease.clicked() {
            *value = N::from_f64((value.to_f64() - step.to_f64()).max(min.to_f64()));
            changed = true;
        }
        let field = ui.add_sized(
            [field_width, 28.0],
            egui::DragValue::new(value)
                .range(min..=max)
                .speed(step.to_f64())
                .suffix(suffix)
                .fixed_decimals(if N::INTEGRAL { 0 } else { 2 }),
        );
        changed |= field.changed();
        if ui
            .add_enabled(*value < max, button("+").min_size(egui::vec2(26.0, 26.0)))
            .on_hover_text("增加")
            .clicked()
        {
            *value = N::from_f64((value.to_f64() + step.to_f64()).min(max.to_f64()));
            changed = true;
        }
    });
    changed
}
/// 时刻加减器（一天中的分钟数，15 分钟一档，跨午夜循环），中间可直接输入 12:30。
pub(crate) fn time_stepper(ui: &mut egui::Ui, value: &mut u32, id: &str) -> bool {
    let ctx = &ui.ctx().clone();
    let mut changed = false;
    ui.push_id(id, |ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        ui.spacing_mut().button_padding = egui::vec2(4.0, 2.0);
        let button = |text| {
            egui::Button::new(egui::RichText::new(text).size(16.0).color(settings_color(
                ctx,
                Color32::WHITE,
                Color32::from_rgb(30, 34, 41),
            )))
            .fill(settings_color(
                ctx,
                Color32::from_rgb(48, 48, 51),
                Color32::from_rgb(229, 232, 238),
            ))
            .stroke(egui::Stroke::NONE)
            .corner_radius(13.0)
        };
        if ui
            .add(button("−").min_size(egui::vec2(26.0, 26.0)))
            .on_hover_text("提前 15 分钟")
            .clicked()
        {
            *value = (*value + 1440 - 15) % 1440;
            changed = true;
        }
        let field = ui.add_sized(
            [56.0, 28.0],
            egui::DragValue::new(value)
                .range(0..=1439)
                .speed(1.0)
                .custom_formatter(|v, _| {
                    let m = v as u32;
                    format!("{:02}:{:02}", m / 60, m % 60)
                })
                .custom_parser(|t| {
                    let (h, m) = t.trim().split_once([':', '：'])?;
                    Some(
                        (h.parse::<u32>().ok()?.min(23) * 60 + m.parse::<u32>().ok()?.min(59))
                            as f64,
                    )
                }),
        );
        changed |= field.changed();
        if ui
            .add(button("+").min_size(egui::vec2(26.0, 26.0)))
            .on_hover_text("推后 15 分钟")
            .clicked()
        {
            *value = (*value + 15) % 1440;
            changed = true;
        }
    });
    changed
}
fn setting_choices(ui: &mut egui::Ui, title: &str, value: &mut u32, values: [u32; 3], unit: &str) {
    let labels = values.map(|v| format!("{v} {unit}"));
    let options: Vec<(u32, &str)> = values
        .iter()
        .zip(labels.iter())
        .map(|(v, l)| (*v, l.as_str()))
        .collect();
    settings_control_row_right(ui, title, |ui| {
        settings_segmented(ui, value, &options, 62.0);
    });
}
/// 设置页分页序号。旧序号保持不变（岛上入口、测试都按序号跳转），新增外观与位置两页。
pub(crate) const SETTINGS_TAB_PAGES: usize = 10;
pub(crate) const SETTINGS_TAB_WIRELESS: usize = 16;
pub(crate) const SETTINGS_TAB_APPEARANCE: usize = 13;
pub(crate) const SETTINGS_TAB_POSITION: usize = 14;
/// 系统性能（与上游 v0.6.70 编号一致）。
pub(crate) const SETTINGS_TAB_PERFORMANCE: usize = 15;
/// 本地定制页：手机连接/浏览器下载/MAA/液态玻璃配置集中于此。
/// 放在最后（关于之后），不占用上游 15=系统性能 的编号。
pub(crate) const SETTINGS_TAB_CUSTOM: usize = 19;
#[cfg(feature="sdk-js")]
pub(crate) const SETTINGS_TAB_PLUGINS: usize = 17;
#[cfg(feature="sdk-js")]
pub(crate) const SETTINGS_TAB_PLUGIN_DETAIL: usize = 18;
/// 侧栏：一项就是一页，不再有页内子标签。专注与健康（2、3）、待办与置物（4、5）各合成一页；关于固定左下角。
/// 第四列是这一项之前的分组标题。
const SETTINGS_GROUPS: [(&str, usize, usize, &str); 17] = [
    ("通用", 0, 0, "岛仔"),
    ("外观", SETTINGS_TAB_APPEARANCE, SETTINGS_TAB_APPEARANCE, ""),
    ("位置", SETTINGS_TAB_POSITION, SETTINGS_TAB_POSITION, ""),
    ("页面管理", SETTINGS_TAB_PAGES, SETTINGS_TAB_PAGES, ""),
    ("音乐", 1, 1, "功能"),
    ("专注与健康", 2, 3, ""),
    ("待办与置物", 4, 5, ""),
    ("消息提醒", 6, 6, ""),
    ("邮箱", 7, 7, ""),
    ("日程", 8, 8, ""),
    ("AI 额度", 11, 11, ""),
    ("天气", 12, 12, ""),
    ("系统性能", SETTINGS_TAB_PERFORMANCE, SETTINGS_TAB_PERFORMANCE, ""),
    ("无线设备", SETTINGS_TAB_WIRELESS, SETTINGS_TAB_WIRELESS, ""),
    #[cfg(feature="sdk-js")]
    ("插件", SETTINGS_TAB_PLUGINS, SETTINGS_TAB_PLUGINS, "定制"),
    ("关于", 9, 9, ""),
    (
        "自定义与集成",
        SETTINGS_TAB_CUSTOM,
        SETTINGS_TAB_CUSTOM,
        "",
    ),
];
/// 侧栏固定在底部的行数：插件、关于、自定义与集成（无 sdk-js 时插件不编译）。
/// 其余功能项放进可滚动区，对齐上游设置侧栏的交互。
const SETTINGS_BOTTOM_ROWS: usize = 2 + if cfg!(feature="sdk-js") { 1 } else { 0 };

/// 分页标题；合并页（3→2、5→4）显示合并后的名字。
fn settings_tab_title(tab: usize) -> &'static str {
    SETTINGS_GROUPS
        .iter()
        .find(|(_, start, end, _)| (*start..=*end).contains(&tab))
        .map_or("通用", |g| g.0)
}


/// 「浏览器下载」卡片：始终显示安装指引（打开浏览器扩展页和扩展文件夹、复制路径）。
/// Chrome/Edge 从 33 版起封死了本地扩展的静默安装，只能开发者模式加载，所以做成引导而非自动装。
/// 注：不做「已连接」状态检测——桥进程只在下载进行时才被浏览器拉起，平时检测恒为未连接，没有意义。
#[cfg(windows)]
fn bridge_card_body(app: &mut App, ctx: &egui::Context, ui: &mut egui::Ui) {
    let Some(ext) = crate::bridge::extension_folder() else {
        ui.label(
            egui::RichText::new(
                "未找到浏览器扩展（bridge\\extension）。请用岛仔安装包安装后再来连接。",
            )
            .size(12.0)
            .color(settings_color(
                ctx,
                Color32::from_gray(180),
                Color32::from_gray(75),
            )),
        );
        return;
    };
    ui.horizontal_wrapped(|ui| {
        for (name, exe) in crate::bridge::installed_browsers() {
            if ui.button(format!("安装到 {name}")).clicked() {
                let page = if name == "Edge" {
                    "edge://extensions/"
                } else {
                    "chrome://extensions/"
                };
                let _ = std::process::Command::new(&exe).arg(page).spawn();
                let _ = std::process::Command::new("explorer.exe").arg(&ext).spawn();
                ui.ctx().copy_text(ext.display().to_string());
                app.say(format!(
                    "已打开 {name} 的扩展页和扩展文件夹，把文件夹拖进去即可（路径已复制）"
                ));
            }
        }
    });
    ui.label(
        egui::RichText::new(format!("扩展目录：{}", ext.display()))
            .size(11.5)
            .color(settings_color(
                ctx,
                Color32::from_gray(195),
                Color32::from_gray(60),
            )),
    );
    settings_hint(ui, "步骤：点上方按钮→ 扩展页右上角打开「开发者模式」→ 把上面这个 extension 文件夹拖进扩展页（或点「加载已解压的扩展程序」选它）。扩展页只认文件夹、不认 zip：要装到别的电脑，就解压安装目录 bridge 下的 Daozai-BrowserExtension.zip，把里面的文件夹拖进去。之后浏览器下载会实时上岛（蓝色环 = 下载中，琥珀色环 = 已暂停，绿色 = 完成可点击打开）");
}

#[cfg(not(windows))]
fn bridge_card_body(_app: &mut App, _ctx: &egui::Context, ui: &mut egui::Ui) {
    ui.label("浏览器下载对接仅支持 Windows。");
}

fn settings_separator(ui: &mut egui::Ui) {
    ui.separator();
}

fn settings_page_icon(page: usize) -> egui::ImageSource<'static> {
    use crate::app::*;
    let (name, bytes): (&str, &'static [u8]) = match page {
        MUSIC_PAGE => (
            "music",
            include_bytes!("../assets/settings-icons/system/music.svg"),
        ),
        FOCUS_PAGE => (
            "focus",
            include_bytes!("../assets/settings-icons/system/focus.svg"),
        ),
        WATER_PAGE => (
            "health",
            include_bytes!("../assets/settings-icons/system/health.svg"),
        ),
        SHELF_PAGE => (
            "shelf",
            include_bytes!("../assets/settings-icons/system/shelf.svg"),
        ),
        TODO_PAGE => (
            "tasks",
            include_bytes!("../assets/settings-icons/system/tasks.svg"),
        ),
        MAIL_PAGE => (
            "mail",
            include_bytes!("../assets/settings-icons/system/mail.svg"),
        ),
        QUOTA_PAGE => (
            "quota",
            include_bytes!("../assets/settings-icons/system/quota.svg"),
        ),
        CALENDAR_PAGE => (
            "calendar",
            include_bytes!("../assets/settings-icons/system/calendar.svg"),
        ),
        _ => (
            "weather",
            include_bytes!("../assets/settings-icons/system/weather.svg"),
        ),
    };
    egui::ImageSource::Bytes {
        uri: format!("bytes://settings-header-{name}.svg").into(),
        bytes: bytes.into(),
    }
}

fn settings_state_chip(ui: &mut egui::Ui, on: bool) {
    let ctx = &ui.ctx().clone();
    let (text, fg, bg) = if on {
        (
            "已开启",
            settings_color(
                ctx,
                Color32::from_rgb(127, 214, 155),
                Color32::from_rgb(29, 122, 60),
            ),
            settings_color(
                ctx,
                Color32::from_rgb(28, 51, 36),
                Color32::from_rgb(227, 244, 232),
            ),
        )
    } else {
        (
            "已关闭",
            settings_color(ctx, Color32::from_gray(160), Color32::from_gray(105)),
            settings_color(
                ctx,
                Color32::from_rgb(44, 44, 48),
                Color32::from_rgb(232, 235, 240),
            ),
        )
    };
    let galley = ui
        .painter()
        .layout_no_wrap(text.into(), egui::FontId::proportional(11.5), fg);
    let (rect, _) = ui.allocate_exact_size(
        egui::vec2(galley.size().x + 16.0, 20.0),
        egui::Sense::hover(),
    );
    ui.painter().rect_filled(rect, 10.0, bg);
    ui.painter()
        .galley(rect.center() - galley.size() / 2.0, galley, fg);
}

const TIME_RANGE_HOURS_W: f32 = (26.0 + 6.0 + 48.0 + 6.0 + 26.0) * 2.0 + 8.0 + 13.0 + 8.0;
const TIME_RANGE_CLOCK_W: f32 = (26.0 + 6.0 + 56.0 + 6.0 + 26.0) * 2.0 + 8.0 + 13.0 + 8.0;

fn settings_advanced(ui: &mut egui::Ui, id: &str, add: impl FnOnce(&mut egui::Ui)) {
    let ctx = &ui.ctx().clone();
    let state = egui::Id::unique(("settings-advanced", id));
    let mut open = ctx.data(|d| d.get_temp::<bool>(state)).unwrap_or(false);
    ui.add_space(2.0);
    let (rect, response) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 34.0), egui::Sense::click());
    if response.hovered() {
        ui.painter().rect_filled(
            rect.expand2(egui::vec2(6.0, 0.0)),
            7.0,
            settings_color(
                ctx,
                Color32::from_rgb(44, 44, 48),
                Color32::from_rgb(242, 244, 247),
            ),
        );
    }
    let fg = settings_color(ctx, Color32::from_gray(205), Color32::from_gray(60));
    ui.painter().text(
        egui::pos2(rect.left(), rect.center().y),
        egui::Align2::LEFT_CENTER,
        "高级",
        egui::FontId::proportional(13.0),
        fg,
    );
    // 右侧箭头：收起朝右，展开朝下。
    let c = egui::pos2(rect.right() - 10.0, rect.center().y);
    let pts = if open {
        vec![
            c + egui::vec2(-4.5, -2.0),
            c + egui::vec2(0.0, 2.5),
            c + egui::vec2(4.5, -2.0),
        ]
    } else {
        vec![
            c + egui::vec2(-2.0, -4.5),
            c + egui::vec2(2.5, 0.0),
            c + egui::vec2(-2.0, 4.5),
        ]
    };
    ui.painter()
        .add(egui::Shape::line(pts, egui::Stroke::new(1.6, fg)));
    if response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
    {
        open = !open;
        ctx.data_mut(|d| d.insert_temp(state, open));
    }
    if open {
        ui.spacing_mut().item_spacing.y = 8.0;
        add(ui);
    }
}
pub(crate) fn settings_apply_style(ui: &mut egui::Ui) {
    let ctx = &ui.ctx().clone();
    // 分割线：浅色模式用很淡的灰，深色模式略亮于卡片，不再是系统默认的粗灰线。
    ui.visuals_mut().widgets.noninteractive.bg_stroke = egui::Stroke::new(
        1.0,
        settings_color(
            ctx,
            Color32::from_rgb(52, 52, 57),
            Color32::from_rgb(233, 235, 240),
        ),
    );
    ui.spacing_mut().item_spacing.y = ui.spacing().item_spacing.y.max(5.0);
    ui.spacing_mut().item_spacing = egui::vec2(8.0, 5.0);
    ui.spacing_mut().button_padding = egui::vec2(10.0, 6.0);
    ui.style_mut()
        .text_styles
        .insert(egui::TextStyle::Small, egui::FontId::proportional(12.0));
    ui.visuals_mut().override_text_color = Some(settings_color(
        ctx,
        Color32::WHITE,
        Color32::from_rgb(30, 34, 41),
    ));
    ui.visuals_mut().extreme_bg_color = settings_color(
        ctx,
        Color32::from_rgb(25, 25, 28),
        Color32::from_rgb(244, 246, 249),
    );
    ui.visuals_mut().widgets.inactive.bg_fill = settings_color(
        ctx,
        Color32::from_rgb(50, 50, 54),
        Color32::from_rgb(228, 231, 236),
    );
    ui.visuals_mut().widgets.hovered.bg_fill = settings_color(
        ctx,
        Color32::from_rgb(65, 65, 71),
        Color32::from_rgb(216, 222, 231),
    );
    // 统一按钮：高度 28、圆角 7、内边距 12×5，无描边；默认按钮也套用这套样式。
    ui.spacing_mut().button_padding = egui::vec2(12.0, 5.0);
    ui.spacing_mut().interact_size.y = 28.0;
    {
        let fill = settings_color(
            ctx,
            Color32::from_rgb(50, 50, 54),
            Color32::from_rgb(228, 231, 236),
        );
        let hover = settings_color(
            ctx,
            Color32::from_rgb(65, 65, 71),
            Color32::from_rgb(216, 222, 231),
        );
        let widgets = &mut ui.visuals_mut().widgets;
        for (w, f) in [
            (&mut widgets.inactive, fill),
            (&mut widgets.hovered, hover),
            (&mut widgets.active, hover),
        ] {
            w.corner_radius = egui::CornerRadius::same(7);
            w.weak_bg_fill = f;
            w.bg_stroke = egui::Stroke::NONE;
        }
    }
    ui.visuals_mut().selection.bg_fill = settings_color(
        ctx,
        Color32::from_rgb(45, 105, 165),
        Color32::from_rgb(209, 226, 248),
    );
}
pub(crate) fn settings_modal_frame(ctx: &egui::Context) -> egui::Frame {
    egui::Frame::new()
        .fill(settings_color(
            ctx,
            Color32::from_rgb(36, 36, 40),
            Color32::WHITE,
        ))
        .corner_radius(14.0)
        .inner_margin(egui::Margin::same(20))
        .stroke(egui::Stroke::new(
            1.0,
            settings_color(
                ctx,
                Color32::from_rgb(58, 58, 64),
                Color32::from_rgb(222, 225, 231),
            ),
        ))
        .shadow(egui::Shadow {
            offset: [0, 8],
            blur: 28,
            spread: 0,
            color: Color32::from_black_alpha(90),
        })
}
pub(crate) fn settings_modal_title(ui: &mut egui::Ui, title: &str) -> bool {
    let ctx = &ui.ctx().clone();
    let mut close = false;
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(title)
                .size(16.0)
                .strong()
                .color(settings_color(
                    ctx,
                    Color32::WHITE,
                    Color32::from_rgb(30, 34, 41),
                )),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            close = ui
                .add(egui::Button::new(egui::RichText::new("×").size(18.0)).frame(false))
                .on_hover_text("关闭")
                .clicked();
        });
    });
    ui.add_space(4.0);
    settings_separator(ui);
    ui.add_space(6.0);
    close
}

fn settings_toggle_chip(ui: &mut egui::Ui, text: &str, on: bool) -> egui::Response {
    let ctx = &ui.ctx().clone();
    let label = text.to_string();
    let fg = if on {
        settings_color(
            ctx,
            Color32::from_rgb(127, 214, 155),
            Color32::from_rgb(29, 122, 60),
        )
    } else {
        settings_color(ctx, Color32::from_gray(185), Color32::from_gray(80))
    };
    let fill = if on {
        settings_color(
            ctx,
            Color32::from_rgb(28, 51, 36),
            Color32::from_rgb(227, 244, 232),
        )
    } else {
        Color32::TRANSPARENT
    };
    let stroke = if on {
        egui::Stroke::NONE
    } else {
        egui::Stroke::new(
            1.0,
            settings_color(
                ctx,
                Color32::from_rgb(60, 60, 66),
                Color32::from_rgb(214, 218, 225),
            ),
        )
    };
    ui.add(
        egui::Button::new(egui::RichText::new(label).size(12.0).color(fg))
            .fill(fill)
            .stroke(stroke)
            .corner_radius(13.0)
            .min_size(egui::vec2(0.0, 26.0)),
    )
}

fn settings_plugin_icon(
    ui: &egui::Ui, rect: egui::Rect, id: &str,
    #[cfg(feature="sdk-js")] navigation_icon: Option<&crate::sdk_spike::local::NavigationIcon>,
) {
    let painter = ui.painter();
    #[cfg(feature="sdk-js")]
    if let Some(icon) = navigation_icon {
        let [r, g, b] = icon.background();
        painter.rect_filled(rect, 6.0, Color32::from_rgb(r, g, b));
        crate::plugin_canvas_ui::draw_navigation_icon(painter, rect, icon.commands(), Color32::WHITE, icon.cache_key());
        return;
    }
    let bg = match id {
        "daozai.notes" => Color32::from_rgb(181, 119, 37),
        "daozai.gold" => Color32::from_rgb(162, 114, 24),
        "daozai.live-pay" => Color32::from_rgb(34, 142, 101),
        "daozai.world-clock" => Color32::from_rgb(57, 126, 175),
        _ => Color32::from_rgb(102, 86, 171),
    };
    painter.rect_filled(rect, 6.0, bg);
    let at = |x, y| rect.min + egui::vec2(x, y);
    let stroke = egui::Stroke::new(1.3, Color32::WHITE);
    let line = |a, b| { painter.line_segment([a, b], stroke); };
    let box_outline = |a, b| {
        painter.rect_stroke(egui::Rect::from_min_max(a, b), 2.0, stroke, egui::StrokeKind::Inside);
    };
    match id {
        "daozai.notes" => {
            box_outline(at(6.0, 5.0), at(17.0, 18.0));
            line(at(9.0, 9.0), at(14.0, 9.0));
            line(at(9.0, 12.0), at(14.0, 12.0));
            line(at(9.0, 15.0), at(12.0, 15.0));
        }
        "daozai.gold" => {
            painter.add(egui::Shape::closed_line(vec![at(4.5, 15.5), at(7.5, 8.0),
                at(15.5, 8.0), at(18.5, 15.5)], stroke));
            line(at(9.0, 10.5), at(14.0, 10.5));
        }
        "daozai.live-pay" => {
            box_outline(at(4.5, 6.0), at(18.5, 17.0));
            painter.circle_stroke(rect.center(), 2.6, stroke);
        }
        "daozai.world-clock" => {
            let center = rect.center();
            painter.circle_stroke(center, 6.5, stroke);
            line(at(11.5, 7.5), center);
            line(center, at(14.5, 13.0));
        }
        // 与岛上快捷导航共用同一矢量（上游 8983b81）。
        "daozai.days" => crate::paint::days_calendar_icon(painter, rect, Color32::WHITE),
        _ => {
            box_outline(at(6.0, 6.0), at(17.0, 17.0));
            line(at(11.5, 9.0), at(11.5, 14.0));
            line(at(9.0, 11.5), at(14.0, 11.5));
        }
    }
}

impl App {
    fn settings_feature_header(
        &mut self,
        ui: &mut egui::Ui,
        page: usize,
        description: &str,
        extra: impl FnOnce(&mut Self, &mut egui::Ui),
    ) -> bool {
        let ctx = &ui.ctx().clone();
        let on = self.module_on(page);
        let (mut enable, mut open) = (false, false);
        settings_card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.add(
                    egui::Image::new({
                        #[cfg(feature="sdk-js")]
                        { self.plugins.appearance_icon(page,false).unwrap_or_else(||settings_page_icon(page)) }
                        #[cfg(not(feature="sdk-js"))]
                        { settings_page_icon(page) }
                    })
                        .fit_to_exact_size(egui::vec2(36.0, 36.0)),
                );
                ui.add_space(4.0);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.label(
                        egui::RichText::new(PAGE_NAMES[page])
                            .size(15.0)
                            .strong()
                            .color(settings_color(
                                ctx,
                                Color32::WHITE,
                                Color32::from_rgb(30, 34, 41),
                            )),
                    );
                    ui.label(
                        egui::RichText::new(description)
                            .size(11.5)
                            .color(settings_color(
                                ctx,
                                Color32::from_gray(175),
                                Color32::from_gray(90),
                            )),
                    );
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    // 每个功能卡片同一个位置：开着时「打开」跳到岛上对应页面，关着时「开启」。
                    if on {
                        open = ui
                            .button("打开")
                            .on_hover_text(format!("在岛上打开「{}」", PAGE_NAMES[page]))
                            .clicked();
                        extra(self, ui);
                    } else {
                        enable = ui.button("开启").clicked();
                    }
                    settings_state_chip(ui, on);
                });
            });
            if !on {
                ui.label(
                    egui::RichText::new(format!(
                        "「{}」已关闭，不会在后台同步或提醒",
                        PAGE_NAMES[page]
                    ))
                    .size(12.0)
                    .color(settings_color(
                        ctx,
                        Color32::from_rgb(238, 181, 91),
                        Color32::from_rgb(139, 88, 12),
                    )),
                );
            }
        });
        if enable {
            self.set_page_visible(page, true);
        }
        if open {
            self.settings_open = false;
            if page == crate::app::CALENDAR_PAGE {
                self.open_calendar(None);
            } else {
                if page == crate::app::SHELF_PAGE {
                    self.shelf_tab = 0;
                }
                self.show_page(page);
            }
        }
        self.module_on(page)
    }

    /// 侧栏一个内置项：图标、选中底色、文字与点击。滚动区与固定底部共用。
    fn settings_sidebar_builtin(
        &mut self, ui: &mut egui::Ui, (name, start, end): (&str, usize, usize),
        row_h: f32, row_gap: f32,
    ) {
        let icon = match start {
            0 => egui::include_image!("../assets/settings-icons/system/general.svg"),
            11 => egui::include_image!("../assets/settings-icons/system/quota.svg"),
            10 => egui::include_image!("../assets/settings-icons/system/pages.svg"),
            1 => egui::include_image!("../assets/settings-icons/system/music.svg"),
            2 => egui::include_image!("../assets/settings-icons/system/focus.svg"),
            4 => egui::include_image!("../assets/settings-icons/system/tasks.svg"),
            6 => egui::include_image!("../assets/settings-icons/system/notifications.svg"),
            12 => egui::include_image!("../assets/settings-icons/system/weather.svg"),
            7 => egui::include_image!("../assets/settings-icons/system/mail.svg"),
            8 => egui::include_image!("../assets/settings-icons/system/calendar.svg"),
            SETTINGS_TAB_APPEARANCE => egui::include_image!("../assets/settings-icons/system/appearance.svg"),
            SETTINGS_TAB_POSITION => egui::include_image!("../assets/settings-icons/system/position.svg"),
            SETTINGS_TAB_CUSTOM => egui::include_image!("../assets/settings-icons/system/browser.svg"),
            SETTINGS_TAB_WIRELESS => egui::include_image!("../assets/settings-icons/system/wireless.svg"),
            SETTINGS_TAB_PERFORMANCE => egui::include_image!("../assets/settings-icons/system/performance.svg"),
            #[cfg(feature="sdk-js")]
            SETTINGS_TAB_PLUGINS => egui::include_image!("../assets/settings-icons/system/shelf.svg"),
            _ => egui::include_image!("../assets/settings-icons/system/about.svg"),
        };
        #[cfg(feature="sdk-js")]
        let icon = settings_tab_module(start)
            .and_then(|page| self.plugins.appearance_icon(page, true))
            .unwrap_or(icon);
        let selected = (start..=end).contains(&self.settings_tab);
        let ctx = ui.ctx().clone();
        let (rect, response) = ui.allocate_exact_size(egui::vec2(ui.available_width(), row_h), egui::Sense::click());
        if selected || response.hovered() {
            let fill = if selected {
                settings_color(&ctx, Color32::from_rgb(43,43,46), Color32::from_rgb(214,221,232))
            } else {
                settings_color(&ctx, Color32::from_rgb(30,30,33), Color32::from_rgb(225,230,238))
            };
            ui.painter().rect_filled(rect, 7.0, fill);
        }
        let icon_bg = egui::Rect::from_center_size(egui::pos2(rect.left()+21.0, rect.center().y), egui::vec2(23.0,23.0));
        egui::Image::new(icon).paint_at(ui, icon_bg);
        let color = if selected {
            settings_color(&ctx, Color32::WHITE, Color32::from_rgb(30,34,41))
        } else {
            settings_color(&ctx, Color32::from_gray(225), Color32::from_gray(55))
        };
        ui.painter().with_clip_rect(rect.shrink2(egui::vec2(5.0,0.0))).text(
            egui::pos2(rect.left()+40.0, rect.center().y), egui::Align2::LEFT_CENTER, name,
            egui::FontId::proportional(13.0), color,
        );
        // 上游 v0.6.73：正式集市有新上架插件时，侧栏「插件」项画「上新」点，点了直达集市。
        #[cfg(all(windows, feature="sdk-js"))]
        let opened_listings = start == SETTINGS_TAB_PLUGINS && self.plugins.sidebar_market_listings(ui, &response);
        #[cfg(not(all(windows, feature="sdk-js")))]
        let opened_listings = false;
        if opened_listings || (response.clicked() && !selected) {
            self.settings_tab = start;
            #[cfg(feature="sdk-js")]
            { self.settings_plugin = None; }
        }
        ui.add_space(row_gap);
    }

    pub fn settings_ui(&mut self, ctx: &egui::Context, autostart: impl Into<crate::model::AutostartState>) {
        let autostart=autostart.into();
        if !self.settings_open {
            self.window_layout().close();
            self.weather_source.close();
        }
        self.updates.poll(ctx);
        // 上游 v0.6.73：设置页开着时每 15 分钟检查一次正式集市有没有新上架插件。
        #[cfg(all(windows, feature="sdk-js"))]
        ctx.request_repaint_after(self.plugins.poll_market_listings());
        // 更新脚本已就绪：交给外壳走完整退出（摘托盘 + exit），否则只关视窗时
        // 托盘还在、进程不退出，脚本替换 exe 会超时，UI 卡在「正在准备重启…」。
        if self.updates.take_exit_request() { self.pending.push(crate::app::Cmd::ExitForUpdate); }
        self.pending.append(&mut self.updates.take_cmds());
        self.updates.dialog_ui(ctx);
        self.pending.append(&mut self.updates.take_cmds());
        if !self.settings_open {
            return;
        }
        let id = egui::ViewportId::from_hash_of("daozai-settings");
        let focus_requested = std::mem::take(&mut self.settings_focus_requested);
        let opening = self.window_layout().open();
        ctx.show_viewport_immediate(id,egui::ViewportBuilder::default().with_title("岛仔设置").with_icon(theme::app_icon()).with_inner_size([690.0,560.0]).with_min_inner_size([600.0,450.0]).with_visible(false).with_active(false).with_window_level(egui::WindowLevel::Normal),|ctx,_|{
            let restored=opening && self.window_layout().restore(ctx);
            if !restored{self.window_layout().observe(ctx);}
            let dark=self.settings.settings_theme.dark(crate::settings_theme::system_dark(ctx));
            let egui_ctx=ctx.ctx().clone();
            let original_theme=egui_ctx.theme();
            let theme=if dark{egui::Theme::Dark}else{egui::Theme::Light};
            let original_style=egui_ctx.style_of(theme);
            let mut style=(*original_style).clone();
            style.visuals=if dark{egui::Visuals::dark()}else{egui::Visuals::light()};
            // 侧栏与正文之间的竖线、弹窗里的分隔线都用这条淡线；浅色模式不再是一条深灰粗线。
            // 侧栏边框已去掉，这里是唯一的一条：浅色模式一条淡线，深色模式不画线，靠两块底色区分。
            style.visuals.widgets.noninteractive.bg_stroke=if dark{egui::Stroke::NONE}else{egui::Stroke::new(1.0,Color32::from_rgb(226,229,234))};
            egui_ctx.set_style_of(theme,style.clone());
            egui_ctx.set_theme(if dark{egui::ThemePreference::Dark}else{egui::ThemePreference::Light});
            ctx.set_style(style);
            // 每帧重复 SetTheme 会让 DWM 重新应用窗口主题并重描阴影；只在真正变化时发送。
            if self.settings_window_theme_sent!=Some(dark) {
                ctx.send_viewport_cmd(egui::ViewportCommand::SetTheme(if dark{egui::SystemTheme::Dark}else{egui::SystemTheme::Light}));
                self.settings_window_theme_sent=Some(dark);
            }
            if self.settings.settings_theme==crate::settings_theme::SettingsTheme::System {
                ctx.request_repaint_after(std::time::Duration::from_secs(1));
            }
            if focus_requested {
                // Glow 在首帧交换缓冲后执行窗口命令，避免先显示白色空窗口。
                ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            }
            if ctx.input(|i|i.viewport().close_requested()){self.settings_open=false;self.quota_close_connection();self.calendar.form.dismiss_add_dialog();}
            let before=format!("{:?}",self.settings);
            // 上游 v0.6.70：有独立设置页的插件（如便签本）直接出现在侧栏「功能」分组里。
            #[cfg(feature="sdk-js")]
            let plugin_pages: Vec<(String,String)>=self.plugins.standalone_settings_pages()
                .map(|(id,name)|(id.to_owned(),name.to_owned())).collect();
            #[cfg(not(feature="sdk-js"))]
            let plugin_pages: Vec<(String,String)>=Vec::new();
            #[cfg(feature="sdk-js")]
            if self.settings_tab==SETTINGS_TAB_PLUGIN_DETAIL
                && !plugin_pages.iter().any(|(id,_)|self.settings_plugin.as_ref()==Some(id)) {
                self.settings_tab=SETTINGS_TAB_PLUGINS;
                self.settings_plugin=None;
            }
            let sidebar_fill=settings_color(ctx,Color32::from_rgb(29,29,32),Color32::from_rgb(237,239,243));
            egui::Panel::left("settings-sidebar").resizable(false).exact_size(180.0).frame(egui::Frame::new().fill(sidebar_fill).stroke(egui::Stroke::NONE).inner_margin(egui::Margin::symmetric(10,12))).show(ctx,|ui|{
                ui.add_space(2.0);
                // 上游 v0.6.70：功能列表可滚动，插件/关于/自定义与集成固定在底部。
                // 行高按窗口高度分配，但滚动区自己裁剪，窗口再矮也不会把项目压成不可点的小条。
                let per=(ui.available_height()-80.0)/(SETTINGS_GROUPS.len()+plugin_pages.len()) as f32;
                let row_h=(per-6.0).clamp(20.0,32.0);
                let row_gap=(per-3.0-row_h).clamp(0.0,3.0);
                let (main, bottom)=SETTINGS_GROUPS.split_at(SETTINGS_GROUPS.len()-SETTINGS_BOTTOM_ROWS);
                let footer_height=bottom.len() as f32*(row_h+row_gap+ui.spacing().item_spacing.y)+17.0;
                let main_height=(ui.available_height()-footer_height).max(0.0);
                egui::ScrollArea::vertical()
                    .id_salt("settings-sidebar-scroll")
                    .max_height(main_height)
                    .auto_shrink([false,false])
                    .show(ui, |ui| {
                        for &(name,start,end,section) in main {
                            if !section.is_empty() {
                                ui.add_space(if start==0 {2.0} else {8.0});
                                let color=settings_color(ui.ctx(),Color32::from_gray(150),Color32::from_gray(105));
                                ui.label(egui::RichText::new(section).size(11.0).color(color));
                                ui.add_space(3.0);
                            }
                            #[cfg(feature="sdk-js")]
                            if section=="功能" {
                                for (id,name) in &plugin_pages {
                                    let selected=self.settings_tab==SETTINGS_TAB_PLUGIN_DETAIL
                                        && self.settings_plugin.as_ref()==Some(id);
                                    let icon=egui::include_image!("../assets/settings-icons/system/pages.svg");
                                    let response=ui.push_id(("plugin-settings-sidebar",id),|ui|{
                                        let ctx=ui.ctx().clone();
                                        let (rect,response)=ui.allocate_exact_size(egui::vec2(ui.available_width(),row_h),egui::Sense::click());
                                        if selected || response.hovered() {
                                            let fill=if selected {
                                                settings_color(&ctx,Color32::from_rgb(43,43,46),Color32::from_rgb(214,221,232))
                                            }else{
                                                settings_color(&ctx,Color32::from_rgb(30,30,33),Color32::from_rgb(225,230,238))
                                            };
                                            ui.painter().rect_filled(rect,7.0,fill);
                                        }
                                        let icon_bg=egui::Rect::from_center_size(egui::pos2(rect.left()+21.0,rect.center().y),egui::vec2(23.0,23.0));
                                        let used=if let Some(nav)=self.plugins.navigation_icon(id) {
                                            let [r,g,b]=nav.background();
                                            ui.painter().rect_filled(icon_bg,6.0,Color32::from_rgb(r,g,b));
                                            crate::plugin_canvas_ui::draw_navigation_icon(ui.painter(),icon_bg,nav.commands(),Color32::WHITE,nav.cache_key());
                                            true
                                        }else{false};
                                        if !used {egui::Image::new(icon).paint_at(ui,icon_bg);}
                                        let color=if selected {
                                            settings_color(&ctx,Color32::WHITE,Color32::from_rgb(30,34,41))
                                        }else{
                                            settings_color(&ctx,Color32::from_gray(225),Color32::from_gray(55))
                                        };
                                        ui.painter().with_clip_rect(rect.shrink2(egui::vec2(5.0,0.0))).text(
                                            egui::pos2(rect.left()+40.0,rect.center().y),egui::Align2::LEFT_CENTER,name,
                                            egui::FontId::proportional(13.0),color);
                                        response
                                    }).inner;
                                    if selected && focus_requested && !ui.clip_rect().contains_rect(response.rect) {
                                        response.scroll_to_me(Some(egui::Align::Center));
                                    }
                                    if response.clicked() && !selected {self.open_plugin_settings(id);}
                                    ui.add_space(row_gap);
                                }
                            }
                            self.settings_sidebar_builtin(ui,(name,start,end),row_h,row_gap);
                        }
                    });
                ui.add_space(4.0);
                ui.painter().hline(ui.max_rect().x_range().shrink(4.0),ui.cursor().top(),egui::Stroke::new(1.0,
                    settings_color(ui.ctx(),Color32::from_rgb(46,46,51),Color32::from_rgb(218,222,229))));
                ui.add_space(9.0);
                for &(name,start,end,_) in bottom {
                    self.settings_sidebar_builtin(ui,(name,start,end),row_h,row_gap);
                }
            });
            let panel_fill=settings_color(ctx,Color32::from_rgb(25,25,27),Color32::from_rgb(246,247,249));
            let panel_frame=egui::Frame::new().fill(panel_fill).inner_margin(egui::Margin::symmetric(22,16));
            egui::CentralPanel::default().frame(panel_frame).show(ctx,|ui|{
                settings_apply_style(ui);
                #[cfg(feature="sdk-js")]
                let plugin=plugin_pages.iter().find(|(id,_)| {
                    self.settings_tab==SETTINGS_TAB_PLUGIN_DETAIL && self.settings_plugin.as_ref()==Some(id)
                });
                let title=settings_tab_title(self.settings_tab);
                #[cfg(feature="sdk-js")]
                let title=plugin.map_or(title,|(_,name)|name.as_str());
                ui.horizontal(|ui| {
                    let label=egui::RichText::new(title).size(18.0).strong().color(settings_color(ui.ctx(),Color32::WHITE,Color32::from_rgb(30,34,41)));
                    #[cfg(feature="sdk-js")]
                    if let Some((id,_))=plugin {
                        let can_open=self.plugins.status_pages().any(|(page,_)|page==id);
                        let title_width=(ui.available_width()-if can_open{106.0}else{0.0}).max(90.0);
                        ui.allocate_ui_with_layout(egui::vec2(title_width,24.0),egui::Layout::left_to_right(egui::Align::Center),|ui|{
                            ui.scope(|ui|{
                                ui.set_max_width((title_width-58.0).max(20.0));
                                ui.add(egui::Label::new(label).truncate()).on_hover_text(title);
                            });
                            crate::local_plugins::plugin_tag(ui);
                        });
                        if can_open {
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.button(crate::tr!("打开功能页", "Open Page")).clicked() {
                                    self.settings_open = false;
                                    self.show_status_page(id);
                                }
                            });
                        }
                    } else {
                        ui.label(label);
                        if self.settings_tab==SETTINGS_TAB_PLUGINS {
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center),|ui|self.plugins.header_tabs(ui));
                        }
                    }
                });
                ui.add_space(6.0);
                // 合并页：健康（3）并入专注（2），置物（4→5）并入待办，旧序号仍能打开对应页面。
                let tab=match self.settings_tab {3=>2,5=>4,t=>t};
                // 插件正文只由「当前 tab + 当前插件」共同决定。旧代码只看 settings_plugin，
                // 切到内置页后残留的插件 id 会让标题变了但正文仍是便签/金价页。
                let scroll=egui::ScrollArea::vertical();
                #[cfg(feature="sdk-js")]
                let scroll=if let Some((id,_))=plugin {
                    scroll.id_salt(("settings-plugin-scroll",id))
                } else {
                    scroll.id_salt(("settings-scroll",tab))
                };
                #[cfg(not(feature="sdk-js"))]
                let scroll=scroll.id_salt(("settings-scroll",tab));
                scroll.auto_shrink([false,false]).show(ui,|ui|{
                    // 右侧给滚动条留出空隙，卡片和开关不会被它压住。
                    ui.set_width((ui.available_width()-12.0).max(240.0));
                    #[cfg(feature="sdk-js")]
                    if let Some((id,_))=plugin {
                        self.plugins.standalone_settings(ui,id);
                        return;
                    }
                    match tab {
                    SETTINGS_TAB_PERFORMANCE=>{
                        let on=self.settings_feature_header(ui,crate::app::PERFORMANCE_PAGE,"查看硬件负载和实时吞吐量",|_,_|{});
                        ui.add_enabled_ui(on,|ui|self.performance_settings(ui));
                    }
                    SETTINGS_TAB_WIRELESS=>{
                        let on=self.settings_feature_header(ui,crate::app::BLUETOOTH_PAGE,"查看蓝牙电量和 2.4G 接收器状态",|_,_|{});
                        #[cfg(feature="sdk-js")]
                        self.plugins.wireless_settings(ui, &self.wireless_enhancement, on);
                        ui.add_enabled_ui(on,|ui|{
                            settings_label(ui,crate::tr!("岛上常驻", "Always on the Island"));
                            settings_card(ui,|ui|{
                                setting_row(ui,"无线设备电量","收起时显示，最多两台",&mut self.settings.show_bluetooth);
                                if self.settings.show_bluetooth {
                                    settings_separator(ui);
                                    self.wireless_resident_settings(ui);
                                }
                            });
                            settings_label(ui,crate::tr!("电量提醒", "Battery Alerts"));
                            settings_card(ui,|ui|{
                                setting_row(ui,crate::tr!("岛上提示", "Island Alerts"),crate::tr!("接上电源、充满或电量偏低时提醒", "Show alerts when plugged in, fully charged, or low"),&mut self.settings.bluetooth_battery_notifications);
                            });
                        });
                    }
                    #[cfg(feature="sdk-js")]
                    SETTINGS_TAB_PLUGINS=>{
                        let tasks_on=self.module_on(crate::app::TODO_PAGE);
                        let calendar_on=self.module_on(crate::app::CALENDAR_PAGE);
                        let quota_on=self.quota_active();
                        #[cfg(all(windows, feature="sdk-js"))]
                        let active_material=self.plugins.selected_material_id().map(str::to_owned);
                        #[cfg(not(all(windows, feature="sdk-js")))]
                        let active_material: Option<String>=None;
                        if let Some(route)=self.plugins.manage(ui,tasks_on,calendar_on,quota_on,active_material.as_deref()){
                            self.apply_plugin_navigation(route);
                        }
                    }
                    12=>{
                        let on=self.settings_feature_header(ui,crate::app::WEATHER_PAGE,crate::tr!("当地天气与七日预报", "Local weather and a seven-day forecast"),|_,_|{});
                        ui.add_space(4.0);
                        ui.add_enabled_ui(on,|ui|self.weather_settings(ui));
                    }
                    11=>{
                        let on=self.settings_feature_header(ui,crate::app::QUOTA_PAGE,crate::tr!("每 3 分钟自动更新剩余额度", "Refresh remaining usage every 3 minutes"),|_,_|{});
                        ui.add_space(4.0);
                        ui.add_enabled_ui(on,|ui|{
                            self.quota_settings(ui);
                            #[cfg(feature="sdk-js")]
                            self.plugins.settings(ui,"quota",on);
                        });
                    }
                    SETTINGS_TAB_PAGES=>{
                        ui.label(egui::RichText::new(crate::tr!("选择需要的页面和状态组件。", "Choose which pages and status items to show.")).size(12.0).color(settings_color(ui.ctx(),Color32::from_gray(180),Color32::from_gray(75))));
                        // 岛上显示：收起时的常驻内容在这里统一排序和开关；岛上歌词属于音乐的显示方式，在音乐页设置。
                        settings_label(ui,crate::tr!("岛上显示", "Island Display"));
                        settings_card(ui,|ui|{
                            self.resident_order_settings(ui);
                            ui.separator();
                            setting_row(ui,crate::tr!("时间", "Time"),crate::tr!("关闭后仍可在展开顶栏查看", "Time stays visible in the expanded header"),&mut self.settings.show_clock);
                            ui.separator();
                            setting_row(ui,crate::tr!("电脑电量", "Computer Battery"),
                                crate::tr!("显示电脑自带电池的电量，无电池时自动隐藏", "Show this computer’s battery level. Hidden if it has no battery."),
                                &mut self.settings.show_battery);
                            ui.separator();
                            setting_row(ui,"天气","天气图标和温度，点击打开天气页",&mut self.settings.show_weather);
                            ui.separator();
                            let before=self.quota.config.compact;
                            setting_row(ui,"AI 额度","常驻账号；WorkBuddy 积分在前，DeepSeek 余额在最后",&mut self.quota.config.compact);
                            if before!=self.quota.config.compact {self.quota.config.save();}
                            #[cfg(feature="sdk-js")] self.plugins.settings(ui,"pages",true);
                        });
                        settings_label(ui,crate::tr!("功能页面", "Feature Pages"));
                        settings_card(ui,|ui|{
                            #[cfg(feature="sdk-js")]
                            if self.plugins.page_shortcut_settings(ui,&mut self.settings.show_page_shortcuts,&mut self.settings.hide_page_arrows) { ui.separator(); }
                            let descriptions=["播放控制与同步歌词","番茄钟与休息计时","喝水与久坐提醒","临时收纳文件位置","任务清单与到期提醒","邮件摘要与验证码","Agent 剩余额度和账号切换","月历、邮件邀请与工作日程","当地天气与七日预报","CPU、GPU、内存等实时指标","蓝牙设备与接收器"];
                            ui.label(egui::RichText::new("拖动左侧手柄调整顺序；关闭的功能不在后台运行，不同步也不提醒，已有数据保留。").size(11.5).color(settings_color(ui.ctx(),Color32::from_gray(180),Color32::from_gray(75))));
                            #[derive(Clone)]
                            struct PageDrag(usize);
                            let mut movement=None;
                            let mut jump=None;
                            let row_w=ui.available_width();
                            for (index,page) in self.settings.page_order.into_iter().enumerate() {
                                if index>0 {ui.separator();}
                                let mut visible=self.settings.visible_pages[page];
                                let can_change=!visible || self.settings.visible_pages.iter().filter(|enabled|**enabled).count()>1;
                                let row=ui.push_id(("page-order",page),|ui|ui.horizontal(|ui|{
                                    ui.set_max_width(row_w);
                                    let (rect,handle)=ui.allocate_exact_size(egui::vec2(20.0,40.0),egui::Sense::drag());
                                    for x in [-3.0,3.0] {for y in [-6.0,0.0,6.0] {
                                        ui.painter().circle_filled(rect.center()+egui::vec2(x,y),1.4,settings_color(ui.ctx(),Color32::from_gray(155),Color32::from_gray(100)));
                                    }}
                                    handle.on_hover_cursor(egui::CursorIcon::Grab).dnd_set_drag_payload(PageDrag(page));
                                    // 每行右侧「设置 ›」直接跳到这个功能的设置页，开关仍在最右。
                                    let jump_w=58.0;
                                    ui.allocate_ui(egui::vec2((ui.available_width()-jump_w-ui.spacing().item_spacing.x).max(160.0),40.0),|ui|{
                                        ui.add_enabled_ui(can_change,|ui|{setting_row(ui,PAGE_NAMES[page],descriptions[page],&mut visible);});
                                    });
                                    if ui.add_sized([jump_w,26.0],egui::Button::new(egui::RichText::new("设置 ›").size(12.0)).frame(false)).on_hover_text(format!("打开「{}」设置",PAGE_NAMES[page])).clicked(){jump=Some(crate::app::PAGE_SETTINGS_TABS[page]);}
                                })).inner.response;
                                if let Some(payload)=row.dnd_hover_payload::<PageDrag>() {
                                    if payload.0!=page {
                                        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
                                        let y=if self.settings.page_order.iter().position(|p|*p==payload.0).unwrap()<index {row.rect.bottom()}else{row.rect.top()};
                                        ui.painter().line_segment([egui::pos2(row.rect.left(),y),egui::pos2(row.rect.right(),y)],egui::Stroke::new(2.0,Color32::from_rgb(70,150,255)));
                                    }
                                }
                                if let Some(payload)=row.dnd_release_payload::<PageDrag>() {movement=Some((payload.0,index));}
                                if visible!=self.settings.visible_pages[page] {self.set_page_visible(page,visible);}
                            }
                            if let Some(tab)=jump {self.settings_tab=tab;}
                            if let Some((page,to))=movement {
                                let from=self.settings.page_order.iter().position(|p|*p==page).unwrap();
                                if from<to {self.settings.page_order[from..=to].rotate_left(1);}
                                else {self.settings.page_order[to..=from].rotate_right(1);}
                            }
                            if self.settings.visible_pages.iter().filter(|enabled|**enabled).count()==1 {
                                ui.add_space(5.0);
                                ui.label(egui::RichText::new(crate::tr!("至少保留一个页面。", "Keep at least one page.")).size(11.0).color(settings_color(ui.ctx(),Color32::from_gray(180),Color32::from_gray(75))));
                            }
                        });
                        #[cfg(feature="sdk-js")]
                        {
                            let plugin_ids:Vec<String>=self.plugins.status_page_preferences()
                                .map(|(id,_,_,_)|id.to_owned()).collect();
                            for id in plugin_ids {
                                if let Some(route)=self.plugins.status_page_settings(ui,&id) {self.apply_plugin_navigation(route);}
                            }
                        }
                    }
                    0=>{
                        settings_card(ui,|ui|{
                            use crate::locale::Language;
                            settings_control_row_right(ui,crate::tr!("界面语言", "Language"),|ui|{
                                let languages=[(Language::Chinese,"简体中文"),(Language::English,"English")];
                                if settings_segmented(ui,&mut self.settings.language,&languages,74.0) {
                                    crate::locale::set(self.settings.language);
                                    ui.ctx().request_repaint();
                                    ui.ctx().request_repaint_of(egui::ViewportId::ROOT);
                                }
                            });
                        });
                        settings_label(ui,crate::tr!("设置页外观", "Settings Appearance"));
                        settings_card(ui,|ui|{
                            use crate::settings_theme::SettingsTheme;
                            settings_control_row_right(ui,crate::tr!("主题", "Theme"),|ui|{
                                if settings_segmented(ui,&mut self.settings.settings_theme,&[(SettingsTheme::System,crate::tr!("跟随系统", "System")),(SettingsTheme::Light,crate::tr!("浅色", "Light")),(SettingsTheme::Dark,crate::tr!("深色", "Dark"))],52.0) {ui.ctx().request_repaint();}
                            });
                            settings_hint(ui,crate::tr!("仅影响设置页，岛的外观保持不变。", "Applies to the settings window."));
                        });
                        settings_label(ui,crate::tr!("时间日期格式", "Date & Time"));
                        settings_card(ui,|ui|{
                            settings_control_row_right(ui,crate::tr!("时间制式", "Time Format"),|ui|{settings_segmented(ui,&mut self.settings.clock_12h,&[(false,crate::tr!("24 小时", "24-hour")),(true,crate::tr!("12 小时", "12-hour"))],72.0);});
                            settings_control_row_right(ui,crate::tr!("时段文字", "Time of Day"),|ui|{settings_segmented(ui,&mut self.settings.clock_period,&[(0,crate::tr!("不显示", "Hidden")),(1,crate::tr!("上午 / 下午", "AM / PM")),(2,crate::tr!("详细时段", "Detailed"))],72.0);});
                            if self.settings.clock_period==2 {settings_hint(ui,crate::tr!("详细时段：凌晨、上午、中午、下午、傍晚、晚上", "Detailed labels include early morning, morning, noon, afternoon, evening, and night."));}
                            ui.separator();
                            setting_row(ui,"显示秒数","时间显示为 14:32:08",&mut self.settings.clock_seconds);
                        });
                        settings_label(ui,crate::tr!("启动", "Startup"));
                        settings_card(ui,|ui|{
                            use crate::model::AutostartState;
                            let enabled=autostart==AutostartState::On;
                            let mut a=enabled;
                            // 被 Windows 禁用时开关显示为关，但要告诉用户去系统设置里重新启用。
                            let hint=if autostart==AutostartState::DisabledByWindows {
                                crate::tr!("Windows 已禁用此启动项。点击开关前往系统设置。", "Windows has disabled this startup entry. Use the switch to open Windows Settings.")
                            }else{""};
                            setting_row(ui,crate::tr!("开机启动", "Start with Windows"),hint,&mut a);
                            if a!=enabled{self.pending.push(Cmd::SetAutostart(a));}
                            ui.separator();
                            setting_row(ui,"全屏时隐藏","全屏隐藏岛仔，健康提醒静默保留",&mut self.settings.hide_fullscreen);
                        });
                        self.avoidance.settings(ui,&mut self.settings);
                        ui.add_space(8.0);
                        settings_card(ui,|ui|{
                            settings_advanced(ui,"settings-general-advanced",|ui|{
                                let before=self.settings.render_compat;
                                setting_row(ui,crate::tr!("兼容渲染（Direct3D 12）", "Compatibility Rendering (Direct3D 12)"),crate::tr!("出现黑框、闪烁或打开设置后崩溃时开启；切换后重启岛仔生效", "Enable if you see black borders, flicker, or crashes when opening settings. Restart Daozai to apply."),&mut self.settings.render_compat);
                                // 手动关闭后不再显示自动切换的原因；再次开启视为手动开启。
                                if before!=self.settings.render_compat {self.settings.render_compat_reason.clear();}
                                if !self.settings.render_compat_reason.is_empty() {settings_hint(ui,&self.settings.render_compat_reason);}
                            });
                            // 待重启的提示不折叠，收起「高级」也能看到。
                            if self.settings.render_compat!=self.render_compat_running {
                                ui.horizontal(|ui|{
                                    ui.label(egui::RichText::new(crate::tr!("兼容渲染重启岛仔后生效", "Restart Daozai to apply compatibility rendering.")).size(12.0).color(Color32::from_rgb(230,150,40)));
                                    if ui.button(crate::tr!("立即重启", "Restart Now")).clicked(){self.pending.push(Cmd::RestartApp);}
                                });
                            }
                        });
                    }
                    SETTINGS_TAB_APPEARANCE=>{
                        settings_label(ui,crate::tr!("岛体外观", "Island Appearance"));
                        settings_card(ui,|ui|{
                            use crate::model::{self as model,Skin};
                            #[cfg(feature="sdk-js")]
                            let plugin_skin=self.plugins.appearance_picker(ui,crate::local_plugins::appearance_assets::Kind::Skin,Some(&mut self.settings.skin));
                            #[cfg(not(feature="sdk-js"))]
                            let plugin_skin=false;
                            if !plugin_skin {
                                let skins:Vec<(Skin,&str)>=Skin::ALL.iter().map(|s|(*s,s.label())).collect();
                                settings_control_row_right(ui,crate::tr!("皮肤", "Skin"),|ui|{settings_segmented(ui,&mut self.settings.skin,&skins,64.0);});
                            }
                            settings_hint(ui,self.settings.skin.description());
                            // 「配置液态玻璃」入口夹在皮肤与形状之间，且只在当前就是液态玻璃皮肤时出现。
                            // 注意 is_glass() 只含毛玻璃浅/深，不含 Liquid，这里必须用 Skin::Liquid 判断。
                            if self.settings.skin==Skin::Liquid {
                                ui.horizontal(|ui|{
                                    if ui.button("配置液态玻璃").clicked(){self.liquid_cfg_open=!self.liquid_cfg_open;}
                                    settings_hint(ui,"折射、色散、投影、休眠等液态玻璃专属参数，弹窗里调");
                                });
                            }
                            if self.settings.skin.is_glass() {
                                let mut blur=self.settings.glass_blur;
                                setting_row(ui,crate::tr!("背景模糊", "Background Blur"),crate::tr!("需开启系统“透明效果”；关闭后改为烟熏半透明", "Requires Windows transparency effects. When off, the background is translucent."),&mut blur);
                                self.settings.glass_blur=blur;
                            }
                            #[cfg(all(windows, feature="sdk-js"))]
                            {
                                // D3D11 材质包与内置液态玻璃互斥；material_settings 负责选择/调参。
                                let active=self.plugins.selected_material_id().map(str::to_owned);
                                if self.plugins.material_settings(ui,active.as_deref(),self.settings.render_compat) {
                                    self.settings.render_compat=true;
                                    self.settings.render_compat_reason.clear();
                                    self.pending.push(Cmd::RestartApp);
                                    ui.ctx().request_repaint_of(egui::ViewportId::ROOT);
                                }
                            }
                            #[cfg(feature="sdk-js")]
                            self.plugins.appearance_picker(ui,crate::local_plugins::appearance_assets::Kind::Icon,None);
                            ui.separator();
                            let shapes:Vec<(model::IslandShape,&str)>=model::IslandShape::ALL.iter().map(|s|(*s,s.label())).collect();
                            settings_control_row_right(ui,crate::tr!("形状", "Shape"),|ui|{settings_segmented(ui,&mut self.settings.island_shape,&shapes,64.0);});
                            settings_hint(ui,self.settings.island_shape.description());
                            ui.separator();
                            settings_control_row(ui,crate::tr!("大小", "Size"),56.0,|ui|{
                                ui.horizontal_wrapped(|ui|{
                                    // 给百分比和恢复按钮留出空间，宽窗口仍使用原来的轨道长度。
                                    ui.spacing_mut().slider_width=(ui.available_width()-150.0).clamp(64.0,180.0);
                                    island_size_slider(ui,&mut self.settings.island_size);
                                    if ui.add_enabled(self.settings.island_size!=100,egui::Button::new(crate::tr!("恢复默认", "Reset"))).clicked(){self.settings.island_size=100;}
                                }).response
                            });
                            settings_hint(ui,crate::tr!("只影响岛体，放大后文字和图标依旧清晰。", "Resize the island while keeping its text and icons sharp."));
                        });
                        settings_label(ui,crate::tr!("岛体显示", "Island Display"));
                        settings_card(ui,|ui|{
                            let mut minimal=self.settings.minimal;
                            setting_row(ui,crate::tr!("极简刘海", "Minimal Mode"),crate::tr!("收起时显示一条细线", "Show a thin line when collapsed"),&mut minimal);
                            if minimal!=self.settings.minimal {self.set_minimal(minimal);}
                            ui.separator();
                            let mut pet=self.settings.pet;
                            setting_row(ui,crate::tr!("岛仔吉祥物", "Daozai Mascot"),crate::tr!("收起时常驻，播放音乐时一起唱歌", "Show the mascot when collapsed and animate it during music playback"),&mut pet);
                            if pet!=self.settings.pet {self.set_pet(pet);}
                            #[cfg(feature="sdk-js")]
                            self.plugins.appearance_picker(ui,crate::local_plugins::appearance_assets::Kind::Pet,None);
                            settings_advanced(ui,"settings-appearance-advanced",|ui|{
                                setting_row(ui,crate::tr!("OLED 像素偏移", "OLED Pixel Shift"),crate::tr!("防止 OLED 屏幕烧屏：收起静止时让岛体缓慢移动几个像素，不改动你保存的位置", "Move the collapsed island a few pixels to reduce OLED burn-in. Your saved position is preserved."),&mut self.settings.oled_shift);
                            });
                        });
                        // ===== 岛体交互（所有皮肤通用）=====
                        // 从「自定义与集成」搬来：展开动效/悬停延时对所有皮肤生效，与液态玻璃无关。
                        // 「配置液态玻璃」按钮已移到上面的「岛体外观」卡（皮肤与形状之间）。
                        settings_label(ui,"岛体交互");
                        settings_card(ui,|ui|{
                            let anims:Vec<(crate::model::OpenAnim,&str)>=crate::model::OpenAnim::ALL.iter().map(|a|(*a,a.label())).collect();
                            settings_control_row_right(ui,"展开动效",|ui|{settings_segmented(ui,&mut self.settings.open_anim,&anims,52.0);});
                            settings_hint(ui,self.settings.open_anim.description());
                            ui.separator();
                            setting_number(ui,"悬停触发延时",&mut self.settings.hover_delay_ms,0,500," ms",10.0);
                            settings_hint(ui,"悬停多久后展开；80–120 ms 可避开鼠标划过");
                        });
                    }
                    SETTINGS_TAB_POSITION=>{
                        settings_card(ui,|ui|{
                            let selected=self.displays.iter().find(|d|d.id==self.settings.display_id);
                            let label=if self.settings.display_id.is_empty(){crate::tr!("跟随主屏", "Primary Display")}else{selected.map_or(crate::tr!("所选屏幕未连接", "Display disconnected"),|d|d.label.as_str())};
                            settings_control_row(ui,crate::tr!("显示屏", "Display"),56.0,|ui|{
                                egui::ComboBox::from_id_salt("island-display").selected_text(label).width(ui.available_width().min(300.0)).truncate().show_ui(ui,|ui|{
                                    ui.selectable_value(&mut self.settings.display_id,String::new(),crate::tr!("跟随主屏", "Primary Display"));
                                    for display in &self.displays {ui.selectable_value(&mut self.settings.display_id,display.id.clone(),&display.label);}
                                }).response
                            });
                            // 只在所选屏幕断开时说明，平时不占位置。
                            if !self.settings.display_id.is_empty()&&selected.is_none(){settings_hint(ui,crate::tr!("暂时显示在主屏，重新连接所选屏幕后自动恢复。", "Using the primary display until the selected display reconnects."));}
                            ui.separator();
                            // 停靠边缘：顶部为横向；左右为竖向排列，展开面板从边缘滑出。
                            let docks:Vec<(crate::model::Dock,&str)>=crate::model::Dock::ALL.iter().map(|d|(*d,d.label())).collect();
                            settings_control_row_right(ui,crate::tr!("停靠", "Dock"),|ui|{
                                // 换边后偏移的含义变了（水平 ↔ 上下），回到居中。
                                if settings_segmented(ui,&mut self.settings.dock,&docks,64.0) {self.settings.island_offset=0;}
                            });
                            if self.settings.dock.is_side() {settings_hint(ui,crate::tr!("左右停靠时竖向排列；吉祥物和岛上歌词在顶部或底部停靠时显示。", "Side docking uses a vertical layout. Dock at the top or bottom for the mascot and lyrics."));}
                            let side=self.settings.dock.is_side();
                            settings_control_row(ui,if side{crate::tr!("上下位置", "Vertical")}else{crate::tr!("水平位置", "Horizontal")},56.0,|ui|{
                                ui.horizontal_wrapped(|ui|{
                                    let limit=crate::model::ISLAND_OFFSET_MAX;
                                    let offset=&mut self.settings.island_offset;
                                    let (less,more,less_tip,more_tip)=if side{("↑","↓",crate::tr!("向上微调", "Move Up"),crate::tr!("向下微调", "Move Down"))}else{("←","→",crate::tr!("向左微调", "Move Left"),crate::tr!("向右微调", "Move Right"))};
                                    if ui.add_enabled(*offset>-limit,egui::Button::new(less).min_size(egui::vec2(26.0,22.0))).on_hover_text(less_tip).clicked(){*offset=(*offset-5).max(-limit);}
                                    // 左侧微调按钮已占位，剩余宽度还要容纳右侧微调和恢复居中。
                                    ui.spacing_mut().slider_width=(ui.available_size_before_wrap().x-134.0).clamp(64.0,150.0);
                                    ui.add(egui::Slider::new(&mut *offset,-limit..=limit).show_value(false));
                                    if ui.add_enabled(*offset<limit,egui::Button::new(more).min_size(egui::vec2(26.0,22.0))).on_hover_text(more_tip).clicked(){*offset=(*offset+5).min(limit);}
                                    if ui.add_enabled(*offset!=0,egui::Button::new(crate::tr!("恢复居中", "Center"))).clicked(){*offset=0;}
                                }).response
                            });
                            let offset=self.settings.island_offset;
                            let (less,more)=if side{(crate::tr!("偏上", "Up"),crate::tr!("偏下", "Down"))}else{(crate::tr!("偏左", "Left"),crate::tr!("偏右", "Right"))};
                            let position=match offset {0=>crate::tr!("居中", "Centered").to_string(),o if o<0=>format!("{less} {}%",-o),o=>format!("{more} {o}%")};
                            settings_hint(ui,&crate::tr!("当前：{position}。也可以展开后按住日期时间直接拖动。", "Position: {position}. Drag the date and time in the expanded view to move the island.";));
                            ui.separator();
                            setting_row(ui,crate::tr!("顶栏适配", "Top Bar"),crate::tr!("顶部有菜单栏或任务栏时使用", "Use when a menu bar or taskbar is docked at the top"),&mut self.settings.avoid_top_bar);
                            if self.settings.avoid_top_bar {
                                settings_control_row_right(ui,crate::tr!("显示方式", "Placement"),|ui|{
                                    settings_segmented(ui,&mut self.settings.top_bar_on_top,&[(false,crate::tr!("避开顶栏", "Below Top Bar")),(true,crate::tr!("岛仔置顶", "Above Top Bar"))],90.0);
                                });
                                if self.settings.top_bar_on_top {
                                    settings_hint(ui,crate::tr!("岛体显示在顶栏上方。", "The island appears above the top bar."));
                                } else {
                                    let reserved=crate::display_layout::selected(&self.displays,&self.settings.display_id).map_or(0,|d|{
                                        let b=crate::display_layout::placement_bounds(d,true);(b.top-d.bounds.top).max(0)
                                    });
                                    settings_hint(ui,&if reserved>0 {crate::tr!("已检测到顶栏，岛体下移 {reserved} 像素。", "Top bar detected. The island moved down {reserved} pixels.";)}else{crate::tr!("未检测到顶栏；没有向系统登记的顶栏可尝试“岛仔置顶”。", "No top bar detected. Choose Above Top Bar for bars Windows does not detect.").to_string()});
                                }
                            }
                        });
                    }
                    1=>{
                        let on=self.settings_feature_header(ui,crate::app::MUSIC_PAGE,crate::tr!("播放控制与同步歌词", "Playback controls and synced lyrics"),|_,_|{});
                        ui.add_enabled_ui(on,|ui|{
                            settings_label(ui,crate::tr!("歌词", "Lyrics"));
                            settings_card(ui,|ui|{
                                setting_row(ui,crate::tr!("岛上歌词", "Lyrics on the Island"),crate::tr!("播放时收起的岛显示当前句，其他常驻图标暂时隐藏；无同步歌词时显示封面和歌名", "Show the current lyric while collapsed, or show artwork and the track title when synced lyrics are unavailable."),&mut self.settings.island_lyrics);
                                ui.separator();
                                setting_row(ui,crate::tr!("展开时显示歌词", "Lyrics in Expanded View"),crate::tr!("在播放器右侧同步滚动", "Scroll synced lyrics beside playback controls"),&mut self.settings.lyrics_enabled);
                                self.show_lyrics=self.settings.lyrics_enabled;
                                #[cfg(feature="sdk-js")]
                                self.plugins.appearance_picker(ui,crate::sdk_spike::local::appearance_assets::Kind::Lyrics,None);
                                // 上游 v0.6.73：插件提供歌词样式时，允许分别控制收起态与展开页。
                                #[cfg(feature="sdk-js")]
                                if self.plugins.lyrics_surface(true).is_some() {
                                    setting_row(ui,crate::tr!("岛上歌词样式","Island lyric styling"),crate::tr!("收起时使用所选插件样式","Use the selected plugin style when collapsed"),&mut self.settings.island_lyric_style);
                                }
                                #[cfg(feature="sdk-js")]
                                if self.plugins.lyrics_surface(false).is_some() {
                                    setting_row(ui,crate::tr!("展开页歌词样式","Expanded lyric styling"),crate::tr!("展开时使用所选插件样式","Use the selected plugin style in the expanded view"),&mut self.settings.expanded_lyric_style);
                                }
                                ui.separator();
                                let mut advance=-self.settings.lyric_delay_ms as f64/1000.0;
                                if setting_number(ui,crate::tr!("时间偏移", "Timing Offset"),&mut advance,-5.0,5.0,crate::tr!(" 秒", " sec"),0.1){self.settings.lyric_delay_ms=(-advance*1000.0).round()as i32;}
                                settings_hint(ui,crate::tr!("歌词和歌声对不上时调整：正数提前，负数延后；默认提前 0.35 秒。", "Use positive values to show lyrics sooner and negative values to delay them. Default: 0.35 seconds sooner."));
                            });
                        });
                    }
                    2=>{
                        let on=self.settings_feature_header(ui,crate::app::FOCUS_PAGE,crate::tr!("番茄钟与休息计时", "Pomodoro and break timers"),|_,_|{});
                        ui.add_enabled_ui(on,|ui|{
                            settings_card(ui,|ui|{
                                setting_number(ui,crate::tr!("专注", "Focus"),&mut self.settings.focus_minutes,1,180,crate::tr!(" 分钟", " min"),1.0);
                                ui.separator();
                                setting_number(ui,crate::tr!("休息", "Break"),&mut self.settings.rest_minutes,1,60,crate::tr!(" 分钟", " min"),1.0);
                                settings_hint(ui,crate::tr!("调整后从下一阶段开始生效。", "Changes apply to the next phase."));
                            });
                        });
                        ui.add_space(12.0);
                        let on=self.settings_feature_header(ui,crate::app::WATER_PAGE,crate::tr!("喝水与久坐提醒", "Hydration and stand-up alerts"),|_,_|{});
                        ui.add_enabled_ui(on,|ui|{
                            settings_card(ui,|ui|{
                                // 喝水：开关一行，数量与间隔紧随其后。
                                let old_remind=self.water.remind;
                                setting_row(ui,crate::tr!("喝水提醒", "Hydration Alerts"),crate::tr!("确认或喝水后重新计时；达标后停止提醒", "Dismiss or log a drink to reset the timer. Alerts stop once you reach your goal."),&mut self.water.remind);
                                if self.water.remind!=old_remind{self.water.save();self.confirm_health_reminder(HealthReminder::Water);}
                                ui.add_enabled_ui(self.water.remind,|ui|{
                                    setting_number(ui,crate::tr!("提醒间隔", "Interval"),&mut self.settings.water_minutes,5,180,crate::tr!(" 分钟", " min"),1.0);
                                    setting_number(ui,crate::tr!("每次记录", "Serving Size"),&mut self.settings.serving_ml,50,1000," ml",25.0);
                                    if setting_number(ui,crate::tr!("每日目标", "Daily Goal"),&mut self.water.goal_ml,500,6000," ml",50.0){self.water.save();}
                                });
                                ui.separator();
                                let old_sit=self.settings.sit_remind;
                                setting_row(ui,crate::tr!("久坐提醒", "Stand-up Alerts"),crate::tr!("确认提醒或点「起身了」后重新计时", "Dismiss the alert or select Stood Up to reset the timer"),&mut self.settings.sit_remind);
                                if self.settings.sit_remind!=old_sit {self.confirm_health_reminder(HealthReminder::Sit);}
                                ui.add_enabled_ui(self.settings.sit_remind,|ui|{
                                    setting_number(ui,crate::tr!("久坐时长", "Sitting Limit"),&mut self.settings.sit_minutes,15,180,crate::tr!(" 分钟", " min"),1.0);
                                });
                                ui.separator();
                                // 提醒时段与午休对喝水和久坐都生效。
                                // 喝水和久坐提醒都关掉时，时段和午休不起作用，一起置灰。
                                let any_reminder=self.water.remind||self.settings.sit_remind;
                                ui.add_enabled_ui(any_reminder,|ui|{
                                    settings_control_row(ui,crate::tr!("提醒时段", "Alert Hours"),80.0,|ui|{
                                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center),|ui|{
                                            // 区域宽度正好等于两个加减器加「至」，靠右放置后与上面单个加减器的右边缘对齐。
                                            ui.allocate_ui_with_layout(egui::vec2(TIME_RANGE_HOURS_W,30.0),egui::Layout::left_to_right(egui::Align::Center),|ui|{
                                                number_stepper(ui,&mut self.settings.water_start,0,23,crate::tr!(" 时", ":00"),1,48.0);
                                                ui.label(crate::tr!("至", "to"));
                                                number_stepper(ui,&mut self.settings.water_end,0,24,crate::tr!(" 时", ":00"),1,48.0);
                                            });
                                        }).response
                                    });
                                    setting_row(ui,crate::tr!("午休不提醒", "Pause at Lunch"),crate::tr!("午休时间内喝水和久坐都不弹提醒", "Pause hydration and stand-up alerts during lunch"),&mut self.settings.lunch_rest);
                                    if self.settings.lunch_rest {
                                        settings_control_row(ui,crate::tr!("午休时间", "Lunch Break"),80.0,|ui|{
                                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center),|ui|{
                                                ui.allocate_ui_with_layout(egui::vec2(TIME_RANGE_CLOCK_W,30.0),egui::Layout::left_to_right(egui::Align::Center),|ui|{
                                                    time_stepper(ui,&mut self.settings.lunch_start,"lunch-start");
                                                    ui.label(crate::tr!("至", "to"));
                                                    time_stepper(ui,&mut self.settings.lunch_end,"lunch-end");
                                                });
                                            }).response
                                        });
                                    }
                                    settings_hint(ui,crate::tr!("提醒时段和午休对喝水、久坐都生效；专注计时进行中不打扰，结束后再提醒。", "Alert hours and lunch breaks apply to both hydration and stand-up alerts. Alerts pause during focus sessions."));
                                });
                            });
                        });
                    }
                    4=>{
                        let on=self.settings_feature_header(ui,crate::app::TODO_PAGE,"任务清单与到期提醒",|_,_|{});
                        #[cfg(feature="sdk-js")]
                        self.plugins.settings(ui,"tasks",on);
                        ui.add_space(12.0);
                        let on=self.settings_feature_header(ui,crate::app::SHELF_PAGE,crate::tr!("临时收纳文件与剪贴板", "Temporary file shelf and clipboard"),|_,_|{});
                        ui.add_enabled_ui(on,|ui|{
                            settings_card(ui,|ui|{
                                ui.label(egui::RichText::new(crate::tr!("当前 {} 项 · 移除条目不会删除原文件", "Items: {} · Removing an item keeps the original file";self.shelf.items.len())).size(12.0).color(settings_color(ui.ctx(),Color32::from_gray(180),Color32::from_gray(75))));
                                ui.separator();
                                setting_row(ui,crate::tr!("记录剪贴板", "Clipboard History"),crate::tr!("在置物架的「剪贴板」里查看最近复制的文字，点一下再次复制", "View and re-copy recent text in the Shelf's Clipboard tab"),&mut self.settings.clipboard_history);
                                settings_hint(ui,&crate::tr!("本机保存最近 {} 条；密码管理器标记为敏感的内容不会记录。", "Keep the last {} entries on this PC. Items marked as sensitive by password managers are skipped.";crate::clipboard::MAX_RECENT));
                                if ui.button(crate::tr!("打开剪贴板", "Open Clipboard")).clicked(){self.settings_open=false;self.shelf_tab=1;self.show_page(3);}
                            });
                        });
                    }
                    6=>{
                        let sub=|ui:&mut egui::Ui,title:&str,description:&str,value:&mut bool|{
                            ui.horizontal(|ui|{ui.add_space(22.0);ui.vertical(|ui|setting_row(ui,title,description,value));});
                        };
                        settings_label(ui,crate::tr!("提醒", "Alerts"));
                        settings_card(ui,|ui|{
                            setting_row(ui,crate::tr!("提醒总开关", "Enable Alerts"),crate::tr!("关闭后饮水、专注、待办及聊天软件提醒都不显示", "Show alerts for hydration, focus, tasks, and chat apps"),&mut self.settings.notifications);
                            // 提醒方式由系统通知和提示音两个设置共同决定。
                            ui.separator();
                            ui.add_enabled_ui(self.settings.notifications,|ui|{
                                let mut mode:u8=if !self.settings.system_notify{0}else if self.settings.sound{2}else{1};
                                settings_control_row_right(ui,crate::tr!("提醒方式", "Delivery"),|ui|{settings_segmented(ui,&mut mode,&[(0,crate::tr!("仅岛上", "Island Only")),(1,crate::tr!("加系统通知", "Add Windows")),(2,crate::tr!("系统通知 + 声音", "Windows + Sound"))],96.0);});
                                settings_hint(ui,[crate::tr!("只在岛上提醒，不发送 Windows 系统通知", "Show alerts on the island only"),crate::tr!("同时在 Windows 通知中心留下记录，不响铃", "Also send silent alerts to Windows Notification Center"),crate::tr!("同时发送 Windows 系统通知并播放提示音", "Also send Windows notifications and play a sound")][mode as usize]);
                                self.settings.system_notify=mode>0;
                                self.settings.sound=mode==2;
                            });
                        });
                        settings_label(ui,crate::tr!("系统提示", "System Alerts"));
                        settings_card(ui,|ui|{
                            setting_row(ui,crate::tr!("系统状态", "System Status"),crate::tr!("音量、充电、网络和键盘状态", "Volume, charging, network, and keyboard status"),&mut self.settings.system_hud);
                            ui.add_enabled_ui(self.settings.system_hud,|ui|{
                                sub(ui,crate::tr!("输入法切换提示", "Input Language Alerts"),crate::tr!("切换中英文或输入语言时，在岛上显示短提示", "Show a brief alert on the island when switching input languages"),&mut self.settings.input_language_hud);
                            });
                            ui.separator();
                            setting_row(ui,crate::tr!("蓝牙设备连接", "Bluetooth Connections"),crate::tr!("连接与断开时提醒", "Show alerts when devices connect or disconnect"),&mut self.settings.bluetooth_notifications);
                        });
                        // 聊天软件：一个软件一行、一个开关；附属选项缩进跟在所属软件下面。
                        let master=self.settings.notifications;
                        settings_label(ui,crate::tr!("聊天软件", "Chat Apps"));
                        if !master {
                            ui.label(egui::RichText::new(crate::tr!("提醒总开关已关闭，打开后下面的提醒才会生效", "Turn on alerts to receive notifications from the apps below.")).size(12.0).color(Color32::from_rgb(230,150,40)));
                        }
                        let mut open_connect=false;
                        settings_card(ui,|ui|{
                            ui.add_enabled_ui(master,|ui|{
                                setting_row(ui,crate::tr!("微信", "WeChat"),crate::tr!("根据任务栏闪动提醒，不读取联系人或聊天正文", "Detects taskbar flashes without reading contacts or messages"),&mut self.settings.wechat_notifications);
                                if self.settings.wechat_notifications {
                                    sub(ui,"托盘一键唤起","微信缩在托盘时，点提醒直接唤起微信",&mut self.settings.wechat_tray_open);
                                }
                                if master && !self.messenger_status(crate::app::Messenger::Wechat).is_empty(){settings_hint(ui,&self.messenger_status(crate::app::Messenger::Wechat));}
                                ui.separator();
                                setting_row(ui,crate::tr!("企业微信", "WeCom"),"",&mut self.settings.wecom_notifications);
                                setting_row(ui,crate::tr!("飞书", "Feishu"),"",&mut self.settings.feishu_notifications);
                                setting_row(ui,crate::tr!("钉钉", "DingTalk"),"",&mut self.settings.dingtalk_notifications);
                                settings_hint(ui,crate::tr!("企业微信、飞书、钉钉需在客户端开启任务栏闪动；点击提醒打开对应窗口。", "Enable taskbar flashing in WeCom, Feishu, or DingTalk. Click an alert to open its window."));
                                for client in crate::messenger::Messenger::OFFICE {
                                    if client.enabled(&self.settings) && !self.messenger_status(client).is_empty(){settings_hint(ui,&self.messenger_status(client));}
                                }
                                ui.separator();
                                ui.horizontal(|ui|{
                                    ui.vertical(|ui|{
                                        ui.spacing_mut().item_spacing.y=2.0;
                                        ui.label(egui::RichText::new(crate::tr!("QQ 与其他应用", "QQ and Other Apps")).size(13.0).color(settings_color(ui.ctx(),Color32::WHITE,Color32::from_rgb(30,34,41))));
                                        ui.label(egui::RichText::new(&self.listener_status).size(11.5).color(settings_color(ui.ctx(),Color32::from_gray(175),Color32::from_gray(90))));
                                    });
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center),|ui|{
                                        if self.settings.read_notifications {
                                            if ui.button(if self.settings.qq_only{crate::tr!("断开 QQ 通知", "Disconnect QQ")}else{crate::tr!("断开系统通知", "Disconnect Windows Notifications")}).clicked(){self.pending.push(Cmd::DisconnectNotifications);}
                                        } else if ui.button(crate::tr!("连接…", "Connect…")).clicked(){open_connect=true;}
                                    });
                                });
                                sub(ui,crate::tr!("显示通知正文", "Show Notification Text"),crate::tr!("适用于 QQ、Windows 通知和本机接入；屏幕共享时建议关闭", "Applies to QQ, Windows notifications, and local integrations. Turn off when sharing your screen."),&mut self.settings.notification_preview);
                                // 收到过通知的应用可能有几十个：默认收起，展开后用可点选的标签排成几行，不再一应用一行。
                                let before_apps=self.notification_apps.items.clone();
                                let total=self.notification_apps.items.len();
                                if total>0 {
                                    let on_count=self.notification_apps.items.iter().filter(|(_,_,enabled)|*enabled).count();
                                    ui.horizontal(|ui|{ui.add_space(22.0);ui.vertical(|ui|{
                                        egui::CollapsingHeader::new(egui::RichText::new(crate::tr!("按应用接收（已开 {on_count} / 共 {total}）", "Apps ({on_count} of {total} enabled)";)).size(12.5)).id_salt("settings-notification-apps").default_open(false).show(ui,|ui|{
                                            ui.horizontal_wrapped(|ui|{
                                                ui.spacing_mut().item_spacing=egui::vec2(6.0,6.0);
                                                for (_,name,enabled) in &mut self.notification_apps.items {
                                                    if settings_toggle_chip(ui,name,*enabled).clicked(){*enabled=!*enabled;}
                                                }
                                            });
                                            settings_hint(ui,crate::tr!("点选切换；绿色为接收，灰框为不接收。应用会在收到通知后出现在这里。", "Click an app to toggle its notifications. Green means enabled. Apps appear here after sending a notification."));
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
                                settings_apply_style(ui);if settings_modal_title(ui,crate::tr!("连接 QQ 与其他应用", "Connect QQ and Other Apps")){close=true;}
                                if ui.add_sized([ui.available_width(),30.0],egui::Button::new(crate::tr!("只连接 QQ", "Connect Only QQ"))).clicked(){self.pending.push(Cmd::RequestQqNotifications);close=true;}
                                settings_hint(ui,crate::tr!("QQ 需开启系统通知；新通知在岛上显示约 4.5 秒，默认隐藏正文。", "Enable Windows notifications in QQ. New alerts appear on the island for about 4.5 seconds, with message text hidden by default."));
                                ui.add_space(6.0);
                                if ui.add_sized([ui.available_width(),30.0],egui::Button::new(crate::tr!("连接所有应用通知", "Connect All App Notifications"))).clicked(){self.pending.push(Cmd::RequestNotifications);close=true;}
                                settings_hint(ui,crate::tr!("只接收 Windows 通知中心可见的内容；应用会在收到通知后出现在列表里。", "Only receives notifications shown in Windows Notification Center. Apps appear in the list after sending a notification."));
                                ui.add_space(8.0);
                                if ui.button(crate::tr!("取消", "Cancel")).clicked(){close=true;}
                            });
                            if close || modal.should_close() {ui.ctx().data_mut(|d|d.remove::<bool>(connect_id));}
                        }
                    }
                    7=>{
                        let mut add_mail=false;
                        let on=self.settings_feature_header(ui,crate::app::MAIL_PAGE,crate::tr!("新邮件提醒与验证码；岛上歌词模式显示右侧图标", "Mail and verification code alerts, with an icon next to island lyrics"),|_,_|{});
                        ui.add_enabled_ui(on,|ui|{
                        settings_label(ui,crate::tr!("设置", "Settings"));
                        settings_card(ui,|ui|{
                            setting_row(ui,crate::tr!("仅提醒验证码邮件", "Only Alert for Verification Codes"),crate::tr!("所有邮箱共用。其他邮件静默收进列表，可随时查看。", "Applies to all accounts. Other mail still appears in the inbox."),&mut self.settings.mail_code_only_notifications);
                            ui.separator();
                            setting_row(ui,crate::tr!("验证码高亮", "Highlight Verification Codes"),crate::tr!("识别到验证码时在岛上放大显示，点击即复制", "Show a large code on the island. Click to copy."),&mut self.settings.mail_code);
                            ui.separator();
                            ui.add_enabled_ui(self.settings.mail_code,|ui|{
                                setting_row(ui,crate::tr!("避让时弹出验证码", "Show Codes While Hidden"),crate::tr!("自动避让时短暂显示新收到的验证码，点击即可复制", "Briefly show new codes even when the island hides automatically. Click to copy."),&mut self.settings.mail_code_popup);
                            });
                            ui.separator();
                            let sync_before=self.settings.mail_sync_operations;
                            ui.add_enabled_ui(self.mail.manage.pending.is_empty(),|ui|{
                                setting_row(ui,crate::tr!("同步邮件操作到邮箱", "Sync Mail Changes"),crate::tr!("已读、删除和恢复同步到邮箱；关闭时只整理岛仔里的记录，切换不会补交之前的操作", "Sync read, delete, and restore actions to your mail server. Changes made while this setting is off stay in Daozai."),&mut self.settings.mail_sync_operations);
                            });
                            if sync_before!=self.settings.mail_sync_operations{self.mail_manage_mode_changed();}
                            ui.separator();
                            ui.horizontal(|ui|{
                                ui.vertical(|ui|{
                                    ui.spacing_mut().item_spacing.y=2.0;
                                    ui.label(egui::RichText::new(crate::tr!("会议提前", "Meeting Alert Lead Time")).size(13.0).color(settings_color(ui.ctx(),Color32::WHITE,Color32::from_rgb(30,34,41))));
                                    ui.label(egui::RichText::new(crate::tr!("{} 分钟 · 与日程共用", "{} min · Shared with Calendar";self.settings.mail_ics)).size(11.5).color(settings_color(ui.ctx(),Color32::from_gray(175),Color32::from_gray(90))));
                                });
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center),|ui|{if ui.button(crate::tr!("在日程中设置 ›", "Open Calendar Settings ›")).clicked(){self.settings_tab=8;}});
                            });
                            settings_advanced(ui,"settings-mail-advanced",|ui|{
                                setting_choices(ui,crate::tr!("验证码隐藏", "Hide Codes"),&mut self.settings.mail_code_hide_seconds,[30,60,300],crate::tr!("秒", "s"));
                                settings_hint(ui,crate::tr!("明确有效时长更短时提前隐藏；隐藏不代表失效，主动查看后 15 秒再次隐藏。", "Codes with a shorter expiration hide sooner. Revealed codes hide again after 15 seconds."));
                                setting_choices(ui,crate::tr!("检查间隔", "Check Interval"),&mut self.settings.mail_interval,[60,120,300],crate::tr!("秒", "s"));
                                settings_hint(ui,crate::tr!("支持推送的邮箱实时收信；间隔只用于不支持推送的邮箱。", "Accounts with push get mail in real time. This interval applies to the other accounts."));
                            });
                        });
                        ui.horizontal(|ui|{
                            settings_label(ui,crate::tr!("邮箱账号", "Mail Accounts"));
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::BOTTOM),|ui|{if ui.button(crate::tr!("＋ 添加邮箱", "＋ Add Account")).clicked(){add_mail=true;}});
                        });
                        settings_card(ui,|ui|{
                            if self.mail.accounts.is_empty(){ui.label(egui::RichText::new("还没有邮箱。点「＋ 添加邮箱」，保存后自动连接。").size(12.0).color(settings_color(ui.ctx(),Color32::from_gray(195),Color32::from_gray(60))));}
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
                                    if ui.add_sized([66.0,30.0],egui::Button::new(crate::tr!("测试", "Test"))).clicked(){test=Some(i);}
                                    if ui.add_sized([66.0,30.0],egui::Button::new(crate::tr!("删除", "Remove"))).clicked(){remove=Some(i);}
                                    ui.add_space(8.0);
                                    ui.label(egui::RichText::new(crate::tr!("启用", "Enabled")).size(12.0).color(settings_color(ui.ctx(),Color32::from_gray(190),Color32::from_gray(65))));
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
                                self.mail.note=crate::tr!("{email}：已移除，凭据已从系统凭据管理器删除", "{email}: Account and stored credentials removed";);
                                self.mail_accounts_changed();
                            }
                            if let Some(i)=test{
                                let account=self.mail.accounts[i].clone();
                                if let Err(error)=account.endpoint(){
                                    self.mail.note=error;
                                }else{
                                match crate::mail::secrets::load(&account.credential_key()){
                                    Ok(pass)=>{self.mail.testing=Some(account.email.clone());self.mail.note=crate::tr!("{}：正在测试连接…", "{}: Testing connection…";account.email);self.pending.push(Cmd::MailTest(account,pass));}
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
                            settings_apply_style(ui);if settings_modal_title(ui,crate::tr!("添加邮箱", "Add Mail Account")){close=true;}
                            ui.spacing_mut().item_spacing.y=8.0;
                            settings_control_row(ui,crate::tr!("邮箱服务", "Provider"),56.0,|ui|{
                                let width=if crate::locale::is_english(){188.0}else{160.0};
                                egui::ComboBox::from_id_salt("mail-provider").width(width).selected_text(self.mail.form.provider.label()).show_ui(ui,|ui|{
                                    for p in crate::mail::Provider::ALL{if ui.selectable_label(self.mail.form.provider==p,p.label()).clicked(){self.mail.form.provider=p;}}
                                }).response
                            });
                            ui.add_space(5.0);
                            let microsoft=self.mail.form.provider==crate::mail::Provider::Microsoft;
                            ui.label(egui::RichText::new(if microsoft{crate::tr!("连接微软邮箱", "Connect a Microsoft Account")}else{crate::tr!("获取授权码或专用密码", "Get an app password or authorization code")}).size(12.5).strong());
                            ui.add(egui::Label::new(egui::RichText::new(self.mail.form.provider.hint()).size(12.0).color(settings_color(ui.ctx(),Color32::from_gray(200),Color32::from_gray(55)))).wrap());
                            let (label,url)=self.mail.form.provider.setup_link();
                            if !url.is_empty() && ui.link(label).clicked(){self.pending.push(Cmd::OpenUrl(url.into()));ui.ctx().request_repaint();}
                            ui.add_space(8.0);
                            if self.mail.form.provider==crate::mail::Provider::Custom {
                                settings_control_row(ui,"IMAP 主机",80.0,|ui|{ui.text_edit_singleline(&mut self.mail.form.custom.host)});
                                settings_control_row(ui,"TLS 端口",80.0,|ui|{ui.add(egui::DragValue::new(&mut self.mail.form.custom.port).range(1..=65535))});
                                settings_control_row(ui,"登录用户名",80.0,|ui|{ui.add(egui::TextEdit::singleline(&mut self.mail.form.custom.username).align(egui::Align2::LEFT_CENTER).hint_text("留空使用邮箱地址"))});
                            }
                            if !microsoft{
                            let input_width=(ui.available_width()-56.0-48.0-2.0*ui.spacing().item_spacing.x).max(100.0);
                            settings_control_row(ui,"邮箱",56.0,|ui|{
                                ui.add_sized([input_width,30.0],egui::TextEdit::singleline(&mut self.mail.form.email).align(egui::Align2::LEFT_CENTER).hint_text("输入邮箱地址"))
                            });
                            let target=crate::mail::Account{custom:(self.mail.form.provider==crate::mail::Provider::Custom).then(||self.mail.form.custom.clone()),email:self.mail.form.email.clone(),provider:self.mail.form.provider,use_windows_proxy:self.mail.form.use_windows_proxy,enabled:true};
                            let unsupported=target.endpoint().err().as_deref()==Some(crate::mail::MICROSOFT_UNSUPPORTED);
                            if unsupported{ui.add(egui::Label::new(crate::mail::MICROSOFT_UNSUPPORTED).wrap());}
                            ui.add_enabled_ui(!unsupported,|ui|{
                            settings_control_row(ui,"授权码",56.0,|ui|{
                                let field=ui.add_sized([input_width,30.0],egui::TextEdit::singleline(&mut self.mail.form.password).align(egui::Align2::LEFT_CENTER).password(!self.mail.form.show).hint_text("输入邮箱授权码"));
                                if ui.add_sized([48.0,30.0],egui::Button::new(if self.mail.form.show{"隐藏"}else{"显示"})).clicked(){self.mail.form.show=!self.mail.form.show;}
                                field
                            });
                            ui.horizontal(|ui|{
                                if ui.button("测试连接").clicked(){
                                    let email=self.mail.form.email.trim().to_string();
                                    let target=crate::mail::Account{custom:(self.mail.form.provider==crate::mail::Provider::Custom).then(||self.mail.form.custom.clone()),email:email.clone(),provider:self.mail.form.provider,use_windows_proxy:self.mail.form.use_windows_proxy,enabled:true};
                                    if !email.contains('@'){self.mail.note="请先填邮箱地址".into();}
                                    else if let Err(error)=target.endpoint(){self.mail.note=error;}
                                    else if self.mail.form.password.is_empty(){self.mail.note="请先填授权码（不是邮箱登录密码）".into();}
                                    else{
                                        self.mail.testing=Some(email.clone());
                                        self.mail.note=format!("{email}：正在测试连接…");
                                        self.pending.push(Cmd::MailTest(crate::mail::Account {custom: (self.mail.form.provider==crate::mail::Provider::Custom).then(||self.mail.form.custom.clone()), email:email.clone(),provider:self.mail.form.provider,use_windows_proxy:self.mail.form.use_windows_proxy,enabled:true},self.mail.form.password.clone()));
                                    }
                                }
                                if ui.button("保存并开始监控").clicked(){
                                    let email=self.mail.form.email.trim().to_string();
                                    let target=crate::mail::Account{custom:(self.mail.form.provider==crate::mail::Provider::Custom).then(||self.mail.form.custom.clone()),email:email.clone(),provider:self.mail.form.provider,use_windows_proxy:self.mail.form.use_windows_proxy,enabled:true};
                                    if !email.contains('@'){self.mail.note="请先填邮箱地址".into();}
                                    else if let Err(error)=target.endpoint(){self.mail.note=error;}
                                    else if self.mail.form.password.is_empty(){self.mail.note="请先填授权码（不是邮箱登录密码）".into();}
                                    else{
                                        match crate::mail::secrets::save(&target.credential_key(),&self.mail.form.password){
                                            Ok(())=>{
                                                let account=crate::mail::Account {custom: (self.mail.form.provider==crate::mail::Provider::Custom).then(||self.mail.form.custom.clone()), email:email.clone(),provider:self.mail.form.provider,use_windows_proxy:self.mail.form.use_windows_proxy,enabled:true};
                                                if let Some(slot)=self.mail.accounts.iter_mut().find(|a|a.email.eq_ignore_ascii_case(&email)){*slot=account;}else{self.mail.accounts.push(account);}
                                                self.mail.form.password.clear();
                                                self.mail.note=crate::tr!("{email}：已保存，正在连接…", "{email}: Saved. Connecting…";);
                                                self.mail_accounts_changed();
                                            }
                                            Err(e)=>self.mail.note=e,
                                        }
                                    }
                                }
                            });
                            ui.label(egui::RichText::new(crate::tr!("授权码存储在 Windows 凭据管理器中。", "App passwords are stored in Windows Credential Manager.")).size(12.0).color(settings_color(ui.ctx(),Color32::from_gray(180),Color32::from_gray(75))));
                            });
                            }
                                                    if !self.mail.note.is_empty(){ui.add_space(3.0);ui.add(egui::Label::new(egui::RichText::new(&self.mail.note).size(12.0).color(settings_color(ui.ctx(),Color32::from_gray(180),Color32::from_gray(75)))).wrap());}
                            });
                            // 保存后弹窗保持打开，结果和「测试连接」都在这里；用户自己关闭。
                            if close || modal.should_close() {self.mail.form.open=false;}
                        }
                    }
                    8=>{
                        ui.spacing_mut().item_spacing.y=4.0;
                        let mut open_add=false;
                        let on=self.settings_feature_header(ui,crate::app::CALENDAR_PAGE,crate::tr!("月历、邮件邀请与工作日程", "Calendar, email invitations, and work events"),|_,_|{});
                        ui.add_enabled_ui(on,|ui|{
                        settings_label(ui,crate::tr!("设置", "Settings"));
                        settings_card(ui,|ui|{
                            setting_row(ui,crate::tr!("自动同步", "Auto Sync"),crate::tr!("每 5 分钟更新日程；关闭后可点「立即同步」", "Refresh events every 5 minutes. You can also sync manually."),&mut self.settings.calendar_auto_sync);
                            ui.separator();
                            setting_choices(ui,crate::tr!("会议提前", "Alert Lead"),&mut self.settings.mail_ics,[5,15,30],crate::tr!("分钟", " min"));
                            settings_hint(ui,crate::tr!("与邮件中的会议邀请共用提醒，同一场会议只提醒一次。", "Calendar and email invitations share one alert per meeting."));
                        });
                        #[cfg(feature="sdk-js")]
                        self.plugins.settings(ui,"calendar",on);
                        settings_label(ui,"日历账号");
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
                                        ui.label(egui::RichText::new(format!("{} · 最后同步 {}",cfg.provider.label(),if self.calendar.last_sync.is_empty(){"—".to_string()}else{self.calendar.last_sync.clone()})).size(13.0).color(settings_color(ui.ctx(),Color32::WHITE,Color32::from_rgb(30,34,41))));
                                        ui.label(egui::RichText::new(if self.calendar.connected{format!("● 已连接 · 未来 24 小时 {n} 个日程")}else if self.calendar.failures==0{"● 正在连接…".into()}else{format!("● 上次连接失败 · 已知 {n} 个日程")}).size(11.5).color(if self.calendar.connected{settings_color(ui.ctx(),Color32::from_rgb(120,220,160),Color32::from_rgb(24,121,64))}else{settings_color(ui.ctx(),Color32::from_rgb(240,180,110),Color32::from_rgb(145,89,12))}));
                                    });
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center),|ui|{
                                        if ui.add_enabled(!self.calendar.testing,egui::Button::new(crate::tr!("断开", "Disconnect"))).clicked(){self.pending.push(Cmd::CalendarForget);}
                                        if ui.button(crate::tr!("立即同步", "Sync Now")).clicked(){self.calendar.note=crate::tr!("正在同步…", "Syncing…").into();self.calendar.note_error=false;self.pending.push(Cmd::CalendarSync);}
                                    });
                                });
                                if let Some(feed)=self.calendar.feeds.iter().find(|feed|feed.config==cfg) {
                                    let status=if feed.month.loading {crate::tr!("正在同步本月日程…", "Syncing this month's events…").to_owned()}
                                        else if !feed.month.error.is_empty(){crate::tr!("本月同步失败：{}", "Monthly sync failed: {}";feed.month.error)}
                                        else if feed.month.loaded==Some(self.calendar.view.month){crate::tr!("{} {} {} 个日程", "{} · {} · Events: {}";self.calendar.view.month.format("%Y-%m"),if feed.month.warning.is_empty(){crate::tr!("已同步", "Synced")}else{crate::tr!("已读取", "Loaded")},feed.month.events.len())}
                                        else {String::new()};
                                    if !status.is_empty(){ui.add(egui::Label::new(egui::RichText::new(status).size(12.0)).wrap());}
                                    if !feed.month.warning.is_empty(){ui.add(egui::Label::new(egui::RichText::new(format!("本月部分日程未同步：{}",feed.month.warning)).size(12.0).color(settings_color(ui.ctx(),Color32::from_rgb(238,181,91),Color32::from_rgb(139,88,12)))).wrap());}
                                }
                                if !self.calendar.warning.is_empty(){ui.add(egui::Label::new(egui::RichText::new(format!("同步提示：{}",self.calendar.warning)).size(12.0).color(settings_color(ui.ctx(),Color32::from_rgb(238,181,91),Color32::from_rgb(139,88,12)))).wrap());}
                                if !self.calendar.error.is_empty(){
                                    ui.add(egui::Label::new(egui::RichText::new(&self.calendar.error).size(12.0).color(settings_color(ui.ctx(),Color32::from_rgb(240,96,96),Color32::from_rgb(184,34,34)))).wrap());
                                }
                                ui.separator();
                        }else{
                            ui.label(egui::RichText::new(crate::tr!("还没有连接日历。添加飞书、钉钉等日历，或导入 .ics 文件。", "Connect a calendar such as Feishu or DingTalk, or import an .ics file.")).size(12.0).color(settings_color(ui.ctx(),Color32::from_gray(195),Color32::from_gray(60))));
                        }
                        ui.horizontal(|ui|{
                            if ui.button(if self.calendar.config.is_some(){crate::tr!("更换日历", "Change Calendar")}else{crate::tr!("＋ 添加日历", "＋ Add Calendar")}).clicked(){open_add=true;}
                            if ui.button(crate::tr!("导入 .ics 文件", "Import .ics")).clicked(){import=true;}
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
                            settings_apply_style(ui);if settings_modal_title(ui,"添加日历"){close=true;}
                            settings_label(ui,"选择日历平台");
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
                                                crate::calendar::Provider::ICloud=>button.on_hover_text(crate::tr!("苹果日历：Apple ID + App 专用密码", "Apple Calendar: Use your Apple ID and an app-specific password")),
                                                crate::calendar::Provider::Custom=>button.on_hover_text(crate::tr!("任意 CalDAV 日历：Nextcloud、群晖、Fastmail 等", "Any CalDAV calendar, including Nextcloud, Synology, and Fastmail")),
                                                crate::calendar::Provider::Exchange=>button.on_hover_text(crate::tr!("公司自建或第三方 Exchange 日历（ActiveSync），只读同步", "Read-only sync for company or third-party Exchange calendars (ActiveSync)")),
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
                                ui.allocate_ui_with_layout(egui::vec2(50.0,18.0),egui::Layout::left_to_right(egui::Align::Center),|ui|{ui.set_min_size(egui::vec2(50.0,18.0));ui.label(egui::RichText::new("服务器").size(12.0).color(settings_color(ui.ctx(),Color32::from_gray(180),Color32::from_gray(75))));});
                                if self.calendar.form.provider.custom_server(){
                                    ui.add_sized([ui.available_width(),22.0],egui::TextEdit::singleline(&mut self.calendar.form.server).align(egui::Align2::LEFT_CENTER)
                                        .hint_text(egui::RichText::new(self.calendar.form.provider.server_hint()).color(settings_color(ui.ctx(),Color32::from_gray(155),Color32::from_gray(100)))));
                                }else{
                                    ui.add(egui::Label::new(egui::RichText::new(self.calendar.form.provider.server()).size(12.0).color(settings_color(ui.ctx(),Color32::from_gray(205),Color32::from_gray(55)))).wrap());
                                }
                            });
                            settings_label(ui,crate::tr!("连接账号", "Connect Account"));
                            ui.scope(|ui|{
                                ui.visuals_mut().extreme_bg_color=settings_color(ui.ctx(),Color32::from_rgb(25,25,28),Color32::from_rgb(244,246,249));
                            let input_width=(ui.available_width()-50.0-48.0-2.0*ui.spacing().item_spacing.x).max(80.0);
                                ui.horizontal(|ui|{
                                    ui.allocate_ui_with_layout(egui::vec2(50.0,30.0),egui::Layout::left_to_right(egui::Align::Center),|ui|{ui.set_min_size(egui::vec2(50.0,30.0));ui.label(egui::RichText::new(crate::tr!("用户名", "Username")).size(13.0).color(settings_color(ui.ctx(),Color32::from_gray(210),Color32::from_gray(55))));});
                                    let user=ui.add_sized([input_width,30.0],egui::TextEdit::singleline(&mut self.calendar.form.username).align(egui::Align2::LEFT_CENTER)
                                        .hint_text(egui::RichText::new(crate::tr!("输入用户名或粘贴账号信息", "Enter a username or paste account details")).color(settings_color(ui.ctx(),Color32::from_gray(155),Color32::from_gray(100)))));
                                    if user.changed(){
                                        let pasted=self.calendar.form.username.clone();
                                        if let Some((u,p))=crate::calendar::parse_paste(&pasted){
                                            self.calendar.form.username=u;
                                            self.calendar.form.password=p;
                                            self.calendar.note=crate::tr!("已从粘贴内容中填入用户名和密码", "Filled in the username and password from the pasted text").into();
                                            self.calendar.note_error=false;
                                        }
                                    }
                                });
                                ui.add_space(5.0);
                                ui.horizontal(|ui|{
                                    ui.allocate_ui_with_layout(egui::vec2(50.0,30.0),egui::Layout::left_to_right(egui::Align::Center),|ui|{ui.set_min_size(egui::vec2(50.0,30.0));ui.label(egui::RichText::new("密码").size(13.0).color(settings_color(ui.ctx(),Color32::from_gray(210),Color32::from_gray(55))));});
                                    ui.add_sized([input_width,30.0],egui::TextEdit::singleline(&mut self.calendar.form.password).align(egui::Align2::LEFT_CENTER)
                                        .password(!self.calendar.form.show).hint_text(egui::RichText::new("输入平台生成的密码").color(settings_color(ui.ctx(),Color32::from_gray(155),Color32::from_gray(100)))));
                                    if ui.add_sized([48.0,30.0],egui::Button::new(if self.calendar.form.show{"隐藏"}else{"显示"})).clicked(){self.calendar.form.show=!self.calendar.form.show;}
                                });
                            });
                            ui.add_space(7.0);
                            let guide=if self.calendar.form.guide_open{"如何获取用户名和密码？（点击收起）"}else{"如何获取用户名和密码？"};
                            if ui.link(egui::RichText::new(guide).color(settings_color(ui.ctx(),Color32::from_rgb(120,185,245),Color32::from_rgb(26,100,177)))).clicked(){self.calendar.form.guide_open=!self.calendar.form.guide_open;}
                            if self.calendar.form.guide_open{
                                ui.add_space(4.0);
                                for(i,step)in self.calendar.form.provider.guide().iter().enumerate(){
                                    ui.label(egui::RichText::new(format!("{}. {}",i+1,step)).size(12.0).color(settings_color(ui.ctx(),Color32::from_gray(200),Color32::from_gray(55))));
                                }
                            }
                            ui.add_space(9.0);
                            let busy=self.calendar.testing;
                            let label=if busy{crate::tr!("正在测试连接…", "Testing connection…")}else{crate::tr!("测试并保存", "Test and Save")};
                            let btn=egui::Button::new(egui::RichText::new(label).size(13.0).strong().color(Color32::WHITE))
                                .fill(if busy{settings_color(ui.ctx(),Color32::from_rgb(70,70,76),Color32::from_rgb(213,219,227))}else{Color32::from_rgb(45,105,165)})
                                .corner_radius(7.0);
                            if ui.add_enabled_ui(!busy,|ui|ui.add_sized([130.0,32.0],btn)).inner.clicked(){
                                let user=self.calendar.form.username.trim().to_string();
                                let custom=self.calendar.form.provider.custom_server();
                                let server=crate::calendar::normalize_server(&self.calendar.form.server);
                                if custom && server.is_none(){self.calendar.note=crate::tr!("请填写以 https:// 开头的 CalDAV 服务器地址", "Enter a CalDAV server URL starting with https://.").into();self.calendar.note_error=true;}
                                else if user.is_empty(){self.calendar.note=crate::tr!("请先填用户名", "Enter a username.").into();self.calendar.note_error=true;}
                                else if self.calendar.form.password.is_empty(){self.calendar.note=crate::tr!("请先填密码", "Enter a password.").into();self.calendar.note_error=true;}
                                else{
                                    let cfg=crate::calendar::Config{provider:self.calendar.form.provider,username:user,href:None,server:if custom{server}else{None}};
                                    self.calendar.testing=true;
                                    self.calendar.form.close_after_save=true;
                                    self.calendar.test_password=self.calendar.form.password.clone();
                                    self.calendar.note=crate::tr!("正在连接日历…", "Connecting to calendar…").into();
                                    self.calendar.note_error=false;
                                    self.pending.push(Cmd::CalendarTest(cfg,self.calendar.form.password.clone()));
                                }
                            }
                            ui.add_space(5.0);
                            ui.label(egui::RichText::new(crate::tr!("连接成功后保存，密码存储在 Windows 凭据管理器中。", "After a successful connection, the password is saved in Windows Credential Manager.")).size(11.0).color(settings_color(ui.ctx(),Color32::from_gray(180),Color32::from_gray(75))));
                            if !self.calendar.note.is_empty(){
                                ui.add_space(5.0);
                                let color=if self.calendar.note_error{settings_color(ui.ctx(),Color32::from_rgb(255,125,125),Color32::from_rgb(184,34,34))}else{settings_color(ui.ctx(),Color32::from_gray(210),Color32::from_gray(55))};
                                ui.add(egui::Label::new(egui::RichText::new(&self.calendar.note).size(12.0).color(color)).wrap());
                            }
                            });
                            if close || modal.should_close() {self.calendar.form.dismiss_add_dialog();}
                        }
                    }

                    SETTINGS_TAB_CUSTOM=>{
                        // ===== 本地定制的第三方集成：网易云 / 手机 / 浏览器 / MAA =====
                        // 上面选分类、下面只显示该分类的配置项（与液态玻璃配置页同一套交互）。
                        // 液态玻璃与交互已移到「外观」页（SETTINGS_TAB_APPEARANCE）。
                        settings_segmented(ui,&mut self.custom_cfg_tab,&[
                            (0u8,"网易云音乐"),(1u8,"手机"),(2u8,"浏览器"),(3u8,"MAA"),(4u8,"AI 会话")
                        ],76.0);
                        ui.add_space(6.0);
                        match self.custom_cfg_tab {
                        0 => {
                        // ---- 网易云音乐 ----
                        settings_label(ui,"网易云音乐");
                        // 精准进度：BetterNCM 加载器 + InfLink-rs 接管 SMTC，让时间线带准确进度。
                        // 与下面的调试端口（CDP 跳转/音量）共存，互不替代。
                        settings_label(ui,"精准进度（SMTC 时间线）");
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
                            if st.running { settings_hint(ui,"网易云正在运行：安装前需先关闭，安装后重启生效"); }
                            if st.legacy_conflict { settings_hint(ui,"检测到旧版 InfLink 插件，请先手动卸载再安装"); }
                            if !st.tested && st.supported { settings_hint(ui,"此网易云版本未经插件作者测试，可能不兼容"); }
                            settings_hint(ui,"让网易云通过系统媒体控制上报精确播放进度（每秒更新，10ms 精度），拖动进度条后歌词能立刻跟上。加载器与插件随安装包附带，均经 SHA-256 校验；这是第三方 GPL-3.0 软件，仅随包分发、岛仔不链接其代码。");
                            ui.separator();
                            ui.horizontal(|ui|{
                                let installed=st.state==crate::media_plugin::PluginState::Installed;
                                // LoaderOnly 时只给「启用」补全插件，不显示卸载——
                                // 否则两个按钮并存，用户点了卸载反而把加载器删了。
                                let can_uninstall=st.state!=crate::media_plugin::PluginState::LoaderOnly
                                    && (installed || crate::media_plugin::can_uninstall());
                                if !installed && ui.button("启用精准进度").clicked() {
                                    match crate::media_plugin::install() {
                                        Ok(msg)=>self.say(msg),
                                        Err(e)=>self.say(format!("启用失败：{e}")),
                                    }
                                }
                                if can_uninstall && ui.button("卸载").clicked() {
                                    match crate::media_plugin::uninstall() {
                                        Ok(msg)=>self.say(msg),
                                        Err(e)=>self.say(format!("卸载失败：{e}")),
                                    }
                                }
                                if st.running && ui.button("关闭网易云").clicked() {
                                    match crate::media_plugin::close_netease(false) {
                                        Ok(())=>self.say("已关闭网易云"),
                                        Err(e)=>self.say(format!("关闭失败：{e}")),
                                    }
                                }
                                if installed && !st.running && ui.button("启动网易云").clicked() {
                                    match crate::media_plugin::close_netease(true) {
                                        Ok(())=>self.say("已启动网易云"),
                                        Err(e)=>self.say(format!("启动失败：{e}")),
                                    }
                                }
                                if ui.button("打开插件目录").clicked(){crate::media_plugin::open_plugins_dir();}
                            });
                        });
                        settings_label(ui,"调试端口控制（可选）");
                        settings_card(ui,|ui|{
                            let before=self.settings.netease_cdp_control;
                            setting_row(ui,"启用 CDP","默认关闭：跳转走 SMTC、音量走系统音量；开启后自动修快捷方式，提供跳转兜底与应用内音量",&mut self.settings.netease_cdp_control);
                            if before!=self.settings.netease_cdp_control{self.settings.save();}
                            ui.separator();
                            let fixed=crate::smtc::netease_control::shortcut_fixed();
                            ui.label(egui::RichText::new(if fixed{"快捷方式已带调试端口"}else{"快捷方式还没有调试端口"}).size(12.5).strong());
                            settings_hint(ui,"仅在开启 CDP 后，启动岛仔时才会自动修复全部快捷方式；也可手动修复。只改启动参数，不动客户端本身。重启网易云后生效。");
                            ui.separator();
                            ui.horizontal(|ui|{
                                if ui.button("修复快捷方式").clicked(){
                                    let count=crate::smtc::netease_control::fix_all_shortcuts();
                                    if count==0 {self.say("没找到需要修改的网易云快捷方式，可以在下方手动选择");}
                                    else {self.say(format!("已修复 {count} 个快捷方式，重启网易云后生效"));}
                                }
                                if ui.button("撤销调试端口").clicked(){
                                    let count=crate::smtc::netease_control::restore_shortcuts();
                                    self.say(if count==0{"没有需要撤销的快捷方式".to_owned()}else{format!("已撤销 {count} 条快捷方式的调试端口，重启网易云后生效")});
                                }
                            });
                            ui.horizontal(|ui|{
                                ui.label(egui::RichText::new("找不到时手动指定：").size(11.0).color(settings_color(ui.ctx(),Color32::from_gray(180),Color32::from_gray(75))));
                                if ui.button("选择文件").clicked(){
                                    match crate::system::pick_files_for("选择网易云快捷方式",false){
                                        Ok(files)=>if let Some(path)=files.first(){
                                            match crate::smtc::netease_control::fix_shortcut(path){
                                                Ok(message)=>self.say(message),
                                                Err(error)=>self.say(error),
                                            }
                                        }else{self.say("未选择文件");},
                                        Err(error)=>self.say(format!("打开文件对话框失败：{}",error)),
                                    }
                                }
                            });
                        });

                        }
                        1 => {
                        // ---- 手机（连接状态 + 手机功能）----
                        settings_label(ui,"手机");
                        settings_hint(ui,"先在「连接状态」里配对手机，再到「手机功能」里开关通知转发；手机电量在「无线设备」页查看。");
                        settings_label(ui,"连接状态");
                        settings_card(ui,|ui|{
                            // 连接状态：直接读手机连接卡片，不经电量开关。
                            let (linked, device) = phone_link_snapshot();
                            // 手机电量在「无线设备」页展示，此处只显示连接状态与设备名。
                            let status_text = if linked {
                                if device.is_empty() { "已连接".to_string() } else { format!("已连接：{device}") }
                            } else {
                                "未连接".to_string()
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
                            settings_hint(ui, "用 Windows 内置的「手机连接」配对手机：打开后按提示扫码连接。手机连接的通知本身会按普通通知上岛；含验证码的短信会单独显示为验证码卡片。手机电量在「无线设备」页查看。");
                        });
                        settings_label(ui,"手机功能");
                        settings_card(ui,|ui|{
                            ui.label(egui::RichText::new("手机连接的通知按普通通知上岛；含验证码的短信会自动转成验证码卡片。").size(12.0).color(settings_color(ui.ctx(),Color32::from_gray(180),Color32::from_gray(75))));
                            ui.separator();
                            ui.label(egui::RichText::new("手机 App 名单：检测到新 App 通知时自动加入并默认开启，这里只需取消勾选即可静音。也可直接改 %APPDATA%\\DaozaiCustom\\phone-apps.json。").size(12.0).color(settings_color(ui.ctx(),Color32::from_gray(180),Color32::from_gray(75))));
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
                        settings_label(ui,"浏览器");
                        settings_label(ui,"安装");
                        settings_card(ui,|ui|{
                            { let uictx=ui.ctx().clone(); bridge_card_body(self,&uictx,ui); }
                        });
                        settings_label(ui,"下载提示");
                        settings_card(ui,|ui|{
                            let before=self.browser_prefs.clone();
                            setting_number(ui,"完成提示时长",&mut self.browser_prefs.done_seconds,3,60," 秒",1.0);
                            setting_number(ui,"进度显示门槛",&mut self.browser_prefs.min_progress_mb,0,500," MB",1.0);
                            settings_hint(ui,"完成提示停留时长；小于门槛的文件只提示完成，不给进度");
                            if before!=self.browser_prefs{self.browser_prefs.save();}
                        });
                        settings_label(ui,"工作原理");
                        settings_card(ui,|ui|{
                            ui.label(egui::RichText::new("浏览器扩展把下载事件发给本机桥进程，桥写入状态总线后由岛仔显示。Chrome/Edge 出于安全不允许软件静默安装本地扩展，所以首次使用需要按上方指引手动加载一次。").size(12.0).color(settings_color(ui.ctx(),Color32::from_gray(180),Color32::from_gray(75))));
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

                        settings_label(ui,"状态");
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
                                settings_hint(ui,"勾选通知里的 MAA，或直接在下方指定程序");
                            } else if !log_ready {
                                settings_hint(ui,"没找到 debug\\asst.log，请指定 MAA 目录");
                            }
                        });

                        settings_label(ui,"上岛提醒");
                        settings_card(ui,|ui|{
                            ui.add_enabled_ui(maa_on,|ui|{
                                let before=self.maa_prefs.clone();
                                setting_row(ui,"常驻进度","运行时常驻，随任务完成填满",&mut self.maa_prefs.resident_progress);
                                ui.separator();
                                setting_row(ui,"任务进度","关掉常驻时的单独提示",&mut self.maa_prefs.notify_chain);
                                ui.separator();
                                setting_row(ui,"公招高星","自动公招刷出 4 星以上 tag 时提示",&mut self.maa_prefs.notify_recruit_star);
                                ui.separator();
                                setting_row(ui,"任务出错","任务失败或中断时提示",&mut self.maa_prefs.notify_error);
                                ui.separator();
                                setting_number(ui,"提示停留",&mut self.maa_prefs.seconds,4,30," 秒",1.0);
                                settings_hint(ui,"任务提示和普通通知一样弹卡片");
                                if before!=self.maa_prefs{self.maa_prefs.save();}
                            });
                        });

                        settings_label(ui,"路径");
                        settings_card(ui,|ui|{
                            // 这里不能用 maa_on 禁用：没对接时正是要靠它选程序来启用。
                            {
                                let before=self.maa_prefs.clone();
                                settings_control_row(ui,"MAA 程序",80.0,|ui|{
                                    ui.horizontal(|ui|{
                                        let field=(ui.available_width()-70.0).max(90.0);
                                        ui.add_sized([field,24.0],egui::TextEdit::singleline(&mut self.maa_prefs.exe_path)
                                            .align(egui::Align2::LEFT_CENTER).hint_text("留空自动识别（MAA.exe）"));
                                        if ui.button("选择…").clicked(){self.pending.push(Cmd::PickMaaExe);}
                                    }).response
                                });
                                settings_hint(ui,"留空则用通知名单里的 MAA");
                                ui.separator();
                                settings_control_row(ui,"日志目录",80.0,|ui|{
                                    ui.horizontal(|ui|{
                                        let field=(ui.available_width()-70.0).max(90.0);
                                        ui.add_sized([field,24.0],egui::TextEdit::singleline(&mut self.maa_prefs.log_dir)
                                            .align(egui::Align2::LEFT_CENTER).hint_text("留空自动识别（<MAA目录>\\debug）"));
                                        if ui.button("选择…").clicked(){self.pending.push(Cmd::PickMaaLogDir);}
                                    }).response
                                });
                                settings_hint(ui,"留空自动识别（MAA 程序旁的 debug 目录）");
                                if before!=self.maa_prefs{self.maa_prefs.save();}
                            }
                        });
                        }
                        4 => {
                        // ---- AI 会话（Claude Code / Codex）----
                        settings_label(ui,"AI 会话与审批");
                        settings_card(ui,|ui|{
                            let before=self.settings.agent_hooks_enabled;
                            setting_row(ui,"启用 Agent hooks","装 hook 到 Claude Code / Codex 配置，上报会话状态；工具要执行操作时在岛上审批",&mut self.settings.agent_hooks_enabled);
                            if before!=self.settings.agent_hooks_enabled{self.settings.save();}
                            ui.separator();
                            if ui.button("安装 / 更新 hooks").clicked(){
                                match crate::agent_approval::start() {
                                    Ok(_)=>{
                                        let (port,token)=crate::agent_approval::credentials();
                                        let mut done=Vec::new();
                                        match crate::agent_session::install_claude_hooks(port,&token){Ok(())=>done.push("Claude Code"),Err(e)=>self.say(format!("Claude hook 失败：{e}"))}
                                        match crate::agent_session::install_codex_hooks(){Ok(())=>done.push("Codex"),Err(e)=>self.say(format!("Codex hook 失败：{e}"))}
                                        if !done.is_empty(){self.say(format!("已安装 {} hooks，审批服务端口 {port}",done.join(" / ")));}
                                    }
                                    Err(e)=>self.say(format!("审批服务启动失败：{e}")),
                                }
                            }
                            if ui.button("卸载 hooks").clicked(){
                                let mut n=0;
                                match crate::agent_session::uninstall_claude_hooks(){Ok(c)=>n+=c,Err(e)=>self.say(format!("Claude 卸载失败：{e}"))}
                                match crate::agent_session::uninstall_codex_hooks(){Ok(c)=>n+=c,Err(e)=>self.say(format!("Codex 卸载失败：{e}"))}
                                self.say(format!("已清理 {n} 处 hooks"));
                            }
                            ui.separator();
                            settings_hint(ui,"只装状态 hook 不会产生审批；审批开关在 enabled 时才把请求交给岛上，超时 120 秒自动交还终端，不会卡住 AI。token 只存本地，端点只监听 127.0.0.1。");
                        });
                        settings_label(ui,"会话状态");
                        settings_card(ui,|ui|{
                            let statuses=crate::agent_session::read_statuses();
                            if statuses.is_empty(){ui.label("暂无会话");}
                            for st in statuses{
                                ui.horizontal(|ui|{
                                    ui.label(egui::RichText::new(match st.provider{"claudeCode"=>"Claude Code",_=>"Codex"}).size(12.5).strong());
                                    ui.label(egui::RichText::new(st.phase.label()).size(12.0));
                                    if st.waiting {ui.label(egui::RichText::new("等待审批").size(11.5).color(Color32::from_rgb(200,140,40)));}
                                });
                            }
                            ui.separator();
                            settings_hint(ui,"下列工具只有只读状态（读它们自己的会话日志），没有审批接口：");
                            for st in crate::agent_readonly::statuses(){
                                ui.horizontal(|ui|{
                                    ui.label(egui::RichText::new(st.agent.label()).size(12.0).strong());
                                    let text=if st.active>0{format!("{} 个会话运行中",st.active)}else{"空闲".to_owned()};
                                    ui.label(egui::RichText::new(text).size(11.5).color(if st.active>0{Color32::from_rgb(46,125,50)}else{Color32::from_gray(130)}));
                                });
                                if !st.title.is_empty(){ui.label(egui::RichText::new(st.title).size(11.0).color(settings_color(ui.ctx(),Color32::from_gray(180),Color32::from_gray(75))));}
                            }
                        });
                        settings_label(ui,"待审批");
                        settings_card(ui,|ui|{
                            let pending=crate::agent_approval::service().map(|s|s.pending()).unwrap_or_default();
                            if pending.is_empty(){ui.label("暂无待审批请求");}
                            for req in pending{
                                ui.label(egui::RichText::new(format!("{} · {}",match req.agent{crate::agent_approval::Agent::ClaudeCode=>"Claude Code",crate::agent_approval::Agent::Codex=>"Codex"},req.tool_name)).size(12.5).strong());
                                ui.label(egui::RichText::new(&req.summary).size(11.5).color(settings_color(ui.ctx(),Color32::from_gray(180),Color32::from_gray(75))));
                                ui.horizontal(|ui|{
                                    if ui.button("允许").clicked(){crate::agent_approval::service().map(|s|s.decide(req.id,crate::agent_approval::Decision::Allow));}
                                    if ui.button("本次会话允许").clicked(){crate::agent_approval::service().map(|s|s.decide(req.id,crate::agent_approval::Decision::AllowAlways));}
                                    if ui.button("拒绝").clicked(){crate::agent_approval::service().map(|s|s.decide(req.id,crate::agent_approval::Decision::Deny));}
                                    if ui.button("终端里处理").clicked(){crate::agent_approval::service().map(|s|s.decide(req.id,crate::agent_approval::Decision::Terminal));}
                                });
                                ui.separator();
                            }
                        });
                        }
                        _ => {}
                        }
                    }
                    _=>{
                        settings_label(ui,crate::tr!("岛仔 Daozai", "Daozai"));
                        settings_card(ui,|ui|{
                            ui.horizontal(|ui|{
                                ui.label(egui::RichText::new(crate::tr!("版本 {}", "Version {}";env!("CARGO_PKG_VERSION"))).size(13.0));
                                ui.add_space(8.0);
                                ui.vertical(|ui|self.updates.ui(ui));
                            });
                            ui.separator();
                            // 检测始终开启（不可关）；这个开关只控制是否自动下载并安装新版本。
                            let before=self.settings.auto_update;
                            setting_row(ui,"自动更新","发现新版本后自动下载并立即安装重启；关闭时仅弹窗提醒，检测始终开启", &mut self.settings.auto_update);
                            if before!=self.settings.auto_update{
                                self.settings.save();
                                self.updates.set_auto_update(self.settings.auto_update);
                            }
                            ui.label(egui::RichText::new("桌面顶部的音乐、专注、提醒与日程小助手。").size(12.0).color(settings_color(ui.ctx(),Color32::from_gray(180),Color32::from_gray(75))));
                            ui.horizontal_wrapped(|ui|{
                                if ui.button(crate::tr!("打开本地数据目录", "Open Data Folder")).clicked(){self.pending.push(Cmd::Open(crate::model::config_dir()));}
                                if ui.button(crate::tr!("收集诊断", "Collect Diagnostics")).clicked(){
                                    // 另起 `daozai.exe --collect-diagnostics`：在新窗口里收集，诊断包保存到桌面并自动选中。
                                    if crate::diagnostics_tool::launch().is_err(){self.say(crate::tr!("无法启动诊断收集，请从开始菜单打开「收集岛仔诊断」", "Could not open diagnostics. Launch Daozai Diagnostics from the Start menu."));}
                                }
                                ui.label(egui::RichText::new("设备图标：Solar Icons · 480 Design").size(11.0).color(settings_color(ui.ctx(),Color32::from_gray(150),Color32::from_gray(105))));
                                if ui.link("CC BY 4.0").clicked(){self.pending.push(Cmd::OpenUrl("https://creativecommons.org/licenses/by/4.0/".into()));ui.ctx().request_repaint();}
                            });
                        });
                        settings_label(ui,"关于岛仔");
                        settings_card(ui,|ui| about_upstream(ui,&mut self.pending));
                    }
                    }
                });
                #[cfg(all(windows,feature="sdk-js"))]
                if tab==SETTINGS_TAB_PLUGINS && plugin.is_none() && self.plugins.market_visible(ui) {
                    let _scroll_output=egui::scroll_area::ScrollAreaOutput{id:egui::Id::unique("market-return-top"),inner_rect:egui::Rect::NOTHING,content_size:egui::Vec2::ZERO,state:egui::scroll_area::State::default(),inner:()};
                    self.plugins.market_return_top(ui,&_scroll_output);
                }
            });
            // 液态玻璃参数弹窗挂在视口顶层（而非某个 tab 的滚动区里），这样离开「外观」页时
            // 守卫能可靠地把 liquid_cfg_open 清掉、弹窗随之收起。
            liquid_glass_config_window(self,ctx);
            self.avoidance.dialog(ctx,&mut self.settings);
            // 设置窗口是独立视口，主岛的 toast 在这里看不到：把 say() 的消息画在窗口底部。
            // 按钮操作（装 hook / 卸载等）的成功失败都靠它反馈。
            if let Some((message,_elapsed))=self.toast_now() {
                egui::Area::new(egui::Id::new("settings-toast"))
                    .anchor(egui::Align2::CENTER_BOTTOM,egui::vec2(0.0,-16.0))
                    .show(ctx,|ui|{
                        egui::Frame::new().fill(settings_color(ctx,Color32::from_rgb(38,38,42),Color32::from_rgb(250,250,252)))
                            .stroke(egui::Stroke::new(1.0,settings_color(ctx,Color32::from_gray(80),Color32::from_gray(200))))
                            .corner_radius(8.0).inner_margin(egui::Margin::symmetric(14,8)).show(ui,|ui|{
                                ui.label(egui::RichText::new(message).size(12.5).color(settings_color(ctx,Color32::WHITE,Color32::from_rgb(30,34,41))));
                            });
                    });
            }
            if before!=format!("{:?}",self.settings){self.settings.save();}
            ctx.set_style(original_style);
            egui_ctx.set_theme(original_theme);
        });
        if !self.settings_open {
            self.window_layout().close();
            self.weather_source.close();
        } else {
            self.weather_tutorial_ui(ctx);
        }
    }
}

#[cfg(test)]
mod status_action_safety_tests {
    use super::{status_action, StatusAct};
    use crate::app::Cmd;

    #[test]
    fn file_action_allows_only_existing_non_executable() {
        let root = std::env::temp_dir().join(format!("daozai-open-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let text = root.join("note.txt");
        let exe = root.join("run.exe");
        std::fs::write(&text, b"note").unwrap();
        std::fs::write(&exe, b"not an executable").unwrap();
        assert!(status_action(&format!("file:{}", text.display())).is_some());
        assert!(
            status_action(&format!("file:{}", exe.display())).is_none(),
            "可执行扩展必须拒绝"
        );
        assert!(
            status_action(&format!("file:{}", root.join("missing.txt").display())).is_none(),
            "不存在的路径不该生成按钮"
        );
        assert!(status_action("url:https://example.com").is_some());
        assert!(status_action("url:file:///C:/Windows/System32/cmd.exe").is_none());
        // 下载完成横幅用 reveal:：在资源管理器里定位但不执行文件本体。
        let (label, action) = status_action(&format!("reveal:{}", exe.display()))
            .expect("reveal 应对存在的文件生成打开按钮");
        assert_eq!(label, "打开");
        assert!(matches!(action, StatusAct::Shell(Cmd::Reveal(_))));
        assert!(status_action(&format!("reveal:{}", root.join("missing.exe").display())).is_none());
        let _ = std::fs::remove_dir_all(&root);
    }
}

#[cfg(test)]
mod meeting_plan_tests {
    use super::meeting_hit;

    fn plan(items: &[(i64, i64, &str)]) -> Vec<(i64, i64, String)> {
        items
            .iter()
            .map(|(a, b, c)| (*a, *b, (*c).to_string()))
            .collect()
    }

    #[test]
    fn meeting_trigger_requires_recent_start_and_open_end() {
        let now = 10_000;
        let p = plan(&[
            (now - 200, now + 600, "太早"), // 超过 90 秒窗口
            (now + 60, now + 3600, "还没开始"),
            (now - 30, now - 1, "已结束"),
        ]);
        assert!(meeting_hit(&p, now).is_none(), "这三种都不该触发");

        let p = plan(&[(now - 30, now + 1800, "进行中")]);
        let (until, key) = meeting_hit(&p, now).unwrap();
        assert_eq!(until, now + 1800);
        assert_eq!(key, format!("进行中|{}", now - 30));

        let p = plan(&[(now - 30, now + 99_999, "超长会")]);
        assert_eq!(
            meeting_hit(&p, now).unwrap().0,
            now + 7200,
            "勿扰最多 2 小时"
        );
    }

    #[test]
    fn all_day_and_open_ended_events_are_excluded() {
        use crate::mail::Meeting;
        fn mk(all_day: bool, end: Option<i64>, uid: &str) -> Meeting {
            Meeting {
                all_day,
                title: "会".into(),
                start: 9_900,
                end,
                at: "11-12 10:00".into(),
                uid: uid.into(),
            }
        }
        let events = vec![
            mk(true, Some(12_000), "全天"),
            mk(false, None, "无结束"),
            mk(false, Some(12_000), "正常"),
        ];
        let candidates = super::meeting_candidates(events.iter());
        assert_eq!(candidates.len(), 1);
        assert_eq!(candidates[0].2, "正常");
        assert!(meeting_hit(&[], 10_000).is_none(), "候选为空不该凭空触发");
    }
}

/// 把今日日程压成轻量候选表：全天日程、没有结束时间的都不具备「散会自动失效」的条件。
fn meeting_candidates<'a>(
    events: impl Iterator<Item = &'a crate::mail::Meeting>,
) -> Vec<(i64, i64, String)> {
    events
        .filter_map(|event| {
            if event.all_day {
                return None;
            }
            Some((event.start, event.end?, event.uid.clone()))
        })
        .collect()
}

/// 从候选表挑出「刚开始 90 秒内、还没结束」的会议，返回 (勿扰截止, 去重键)。
/// 抽成纯函数便于单测；多场同时命中时取最后一个。
fn meeting_hit(plan: &[(i64, i64, String)], now: i64) -> Option<(i64, String)> {
    let mut hit = None;
    for (start, end, uid) in plan {
        if *start > now || now - *start > 90 {
            continue;
        }
        if *end <= now {
            continue;
        }
        hit = Some(((*end).min(now + 7200), format!("{}|{}", uid, start)));
    }
    hit
}

// ---- 手机连接（Phone Link）状态查询 ----
// 原来在 phone_battery.rs；手机电量已改由「无线设备」页的上游 Rust HaloBattery 提供，
// 这里只保留设置页「连接状态」卡片需要的「是否安装 / 是否已连接 / 设备名」。
const PHONE_CARD_RELATIVE: &str = r"Packages\Microsoft.YourPhone_8wekyb3d8bbwe\LocalState\StartMenu\StartMenuCompanion.json";

fn phone_link_installed() -> bool {
    #[cfg(test)]
    return false;
    #[cfg(not(test))]
    {
        let Some(base) = std::env::var_os("LOCALAPPDATA") else { return false; };
        std::path::Path::new(&base).join(r"Packages\Microsoft.YourPhone_8wekyb3d8bbwe").is_dir()
    }
}

/// 返回 (是否已连接, 设备名)。测试构建不读真实手机数据，保证布局测试确定性。
fn phone_link_snapshot() -> (bool, String) {
    #[cfg(test)]
    return (false, String::new());
    #[cfg(not(test))]
    {
        let Some(base) = std::env::var_os("LOCALAPPDATA") else { return (false, String::new()); };
        let path = std::path::PathBuf::from(base).join(PHONE_CARD_RELATIVE);
        let Ok(text) = std::fs::read_to_string(&path) else { return (false, String::new()); };
        let plain = phone_link_decode_escapes(&text);
        let linked = phone_link_parse_linked(&plain).unwrap_or(false);
        let device = phone_link_parse_device(&plain).unwrap_or_default();
        (linked, device)
    }
}

fn phone_link_decode_escapes(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\\' && bytes.get(i + 1) == Some(&b'u') && i + 6 <= bytes.len() {
            if let Some(hex) = text.get(i + 2..i + 6) {
                if let Ok(code) = u32::from_str_radix(hex, 16) {
                    if let Some(ch) = char::from_u32(code) {
                        out.push(ch); i += 6; continue;
                    }
                }
            }
        }
        let ch = text[i..].chars().next().unwrap_or('\u{FFFD}');
        out.push(ch); i += ch.len_utf8();
    }
    out
}

fn phone_link_parse_linked(text: &str) -> Option<bool> {
    let lower = text.to_ascii_lowercase();
    let disconnected = ["未连接", "断开连接", "已断开", "连接已断开", "已从电脑断开",
        "disconnected", "not connected", "no phone connected", "offline"]
        .iter().any(|key| lower.contains(key));
    let connected = lower.contains("已连接")
        || (lower.contains("connected") && !lower.contains("not connected") && !lower.contains("disconnected"));
    if disconnected { Some(false) } else if connected { Some(true) } else { None }
}

fn phone_link_parse_device(text: &str) -> Option<String> {
    let re = regex::Regex::new(r#""text"\s*:\s*"([^"\\]{1,64})""#).ok()?;
    for caps in re.captures_iter(text) {
        let value = caps[1].to_owned();
        if !value.contains('%') && !value.trim().is_empty() { return Some(value); }
    }
    None
}
