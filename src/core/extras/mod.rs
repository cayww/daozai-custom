#![allow(dead_code)]
//! 设置、通知队列与岛仔表情。
use crate::app::{
    App, Cmd, Ctl, Env, NotificationSound, Phase, HUD_TRACK_W, HUD_TRACK_X, HUD_W,
};
use crate::page_registry::PAGE_NAMES;
use crate::paint::{Card, H};
use crate::settings_theme::color as settings_color;
use crate::theme::{self, size, W};
use eframe::egui::{self, Color32, Rect};
use std::borrow::Cow;

// 设置分页序号与 tab→page 映射已移到 page_registry；这里再导出，保持既有调用点不变。
pub(crate) use crate::page_registry::{
    settings_tab_module, SETTINGS_BOTTOM_ROWS, SETTINGS_TAB_APPEARANCE, SETTINGS_TAB_CUSTOM,
    SETTINGS_TAB_PAGES, SETTINGS_TAB_PERFORMANCE, SETTINGS_TAB_POSITION, SETTINGS_TAB_WIRELESS,
    SETTINGS_TAB_TIME_ISLAND,
};
#[cfg(feature = "sdk-js")]
pub(crate) use crate::page_registry::{SETTINGS_TAB_PLUGIN_DETAIL, SETTINGS_TAB_PLUGINS};
// 设置 UI 原语已搬到 settings_widgets；这里再导出，保持 17 个设置页的既有 `use crate::extras::*` 不变。
pub(crate) use crate::settings_widgets::*;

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
            Self::Water => crate::t!("extras.drink_water"),
            Self::Sit => crate::t!("extras.stand_up"),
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
                Cow::Owned(crate::t!("extras.new_message_open_name_to_view", name = name))
            }
            _=>Cow::Borrowed(&self.body),
        }
    }
}

fn messenger_display_name(client:crate::app::Messenger)->&'static str {
    use crate::app::Messenger::*;
    match client {
        Wechat=>crate::t!("extras.wechat"),
        Qq=>"QQ",
        WeCom=>crate::t!("extras.wecom"),
        Feishu=>crate::t!("extras.feishu"),
        DingTalk=>crate::t!("extras.dingtalk"),
    }
}

fn network_hud_text(text:&str)->&str {
    match text {
        "网络"=>crate::t!("extras.network"),
        "以太网"=>crate::t!("extras.ethernet"),
        "网络已连接"=>crate::t!("extras.connected"),
        "网络已断开"=>crate::t!("extras.disconnected"),
        _=>text,
    }
}

fn bluetooth_hud_status(status:&str)->&str {
    match status {
        "已连接"=>crate::t!("bluetooth_ui.connected"),
        "已断开"=>crate::t!("extras.disconnected_2"),
        "开始充电"=>crate::t!("extras.charging"),
        "已充满，可以拔掉了"=>crate::t!("extras.fully_charged_unplug_anytime"),
        "电量即将耗尽，请尽快充电"=>crate::t!("extras.battery_critical_charge_now"),
        "电量偏低"=>crate::t!("extras.low_battery"),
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
    // 照搬上游 24bb3156 的完整映射：每类设备用各自的 SVG，不再用通用蓝牙兜底。
    use crate::bt::DeviceKind::*;
    let icon = match kind {
        Headphones => egui::include_image!("../../../assets/device-icons/headphones-round-bold.svg"),
        Earbuds => egui::include_image!("../../../assets/device-icons/earbuds.svg"),
        EarbudsStem => egui::include_image!("../../../assets/device-icons/earbuds-stem.svg"),
        EarbudsStemTips => egui::include_image!("../../../assets/device-icons/earbuds-stem-tips.svg"),
        OpenEar => egui::include_image!("../../../assets/device-icons/open-ear.svg"),
        Bone => egui::include_image!("../../../assets/device-icons/bone.svg"),
        HearingAid => egui::include_image!("../../../assets/device-icons/hearing-aid.svg"),
        Speaker => egui::include_image!("../../../assets/device-icons/speaker-bold.svg"),
        Mic => egui::include_image!("../../../assets/device-icons/mic.svg"),
        Keyboard => egui::include_image!("../../../assets/device-icons/keyboard-bold.svg"),
        Mouse => egui::include_image!("../../../assets/device-icons/mouse-bold.svg"),
        Trackpad => egui::include_image!("../../../assets/device-icons/trackpad.svg"),
        Pen => egui::include_image!("../../../assets/device-icons/pen.svg"),
        Presenter => egui::include_image!("../../../assets/device-icons/presenter.svg"),
        Remote => egui::include_image!("../../../assets/device-icons/remote.svg"),
        Gamepad => egui::include_image!("../../../assets/device-icons/gamepad-bold.svg"),
        JoyCon => egui::include_image!("../../../assets/device-icons/joycon.svg"),
        Phone => egui::include_image!("../../../assets/device-icons/smartphone-bold.svg"),
        Tablet => egui::include_image!("../../../assets/device-icons/tablet.svg"),
        Watch => egui::include_image!("../../../assets/device-icons/watch.svg"),
        Band => egui::include_image!("../../../assets/device-icons/band.svg"),
        Health => egui::include_image!("../../../assets/device-icons/health.svg"),
        Receiver24G => egui::include_image!("../../../assets/device-icons/usb-receiver.svg"),
        Other => egui::include_image!("../../../assets/device-icons/bluetooth-linear.svg"),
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
                "中文" => crate::t!("extras.zh"),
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


mod extra_alerts;
mod extra_health;
mod extra_messenger;
mod extra_settings;
mod extra_status;
mod extra_system;
mod extra_tasks;

impl App {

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


    /// 状态总线触发的番茄钟开关：`on = false` 只是暂停，不重置这一轮。
    pub(crate) fn set_focus_running(&mut self, on: bool) {
        if on {
            if self.pomo.running {
                return;
            }
            self.pomo.phase = crate::app::Phase::Focus;
            self.pomo.remaining = self.phase_secs(crate::app::Phase::Focus);
            self.pomo.running = true;
            self.say(crate::t!("extras.focus_started"));
        } else if self.pomo.running {
            self.pomo.running = false;
            self.say(crate::t!("extras.focus_paused"));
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
        // 界面只画 24×24，缩到 64×64 足够 2x DPI，不把原图整张留在显存。
        let rgba = img.thumbnail(64, 64).to_rgba8();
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
        // 与 device_icon_tinted 的完整映射一致：24 类设备各有专属 SVG。
        let icons: &[&[u8]] = &[
            include_bytes!("../../../assets/device-icons/headphones-round-bold.svg"),
            include_bytes!("../../../assets/device-icons/earbuds.svg"),
            include_bytes!("../../../assets/device-icons/earbuds-stem.svg"),
            include_bytes!("../../../assets/device-icons/earbuds-stem-tips.svg"),
            include_bytes!("../../../assets/device-icons/open-ear.svg"),
            include_bytes!("../../../assets/device-icons/bone.svg"),
            include_bytes!("../../../assets/device-icons/hearing-aid.svg"),
            include_bytes!("../../../assets/device-icons/speaker-bold.svg"),
            include_bytes!("../../../assets/device-icons/mic.svg"),
            include_bytes!("../../../assets/device-icons/keyboard-bold.svg"),
            include_bytes!("../../../assets/device-icons/mouse-bold.svg"),
            include_bytes!("../../../assets/device-icons/trackpad.svg"),
            include_bytes!("../../../assets/device-icons/pen.svg"),
            include_bytes!("../../../assets/device-icons/presenter.svg"),
            include_bytes!("../../../assets/device-icons/remote.svg"),
            include_bytes!("../../../assets/device-icons/gamepad-bold.svg"),
            include_bytes!("../../../assets/device-icons/joycon.svg"),
            include_bytes!("../../../assets/device-icons/smartphone-bold.svg"),
            include_bytes!("../../../assets/device-icons/tablet.svg"),
            include_bytes!("../../../assets/device-icons/watch.svg"),
            include_bytes!("../../../assets/device-icons/band.svg"),
            include_bytes!("../../../assets/device-icons/health.svg"),
            include_bytes!("../../../assets/device-icons/usb-receiver.svg"),
            include_bytes!("../../../assets/device-icons/bluetooth-linear.svg"),
        ];
        assert_eq!(icons.len(), 24, "每类设备都应有专属图标");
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
    // 这几个小按钮要文字和图标一起弹：显式 k_text=s，保证与图标同一弹簧倍率。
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
            if ui.add_enabled((*value - default).abs() > eps, egui::Button::new(crate::t!("extras.reset"))).clicked() {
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
            if ui.add_enabled(*value != default, egui::Button::new(crate::t!("extras.reset"))).clicked() {
                *value = default;
            }
        }).response
    });
    settings_hint(ui, hint);
}

/// （设置页开着 + 外观页 + 玻璃皮肤 + 弹窗开着）；离开外观页或关掉设置窗就自动收起弹窗。
fn liquid_glass_config_window(app: &mut crate::app::App, ctx: &egui::Context) {
    // 液态玻璃/公用参数与「兼容渲染（Direct3D 12）」无关：D3D11 自绘栈下也要能调。
    // 只按入口按钮的显示条件收起弹窗（设置页 + 外观页）。
    if !(app.settings_open && app.settings_tab == SETTINGS_TAB_APPEARANCE) {
        app.liquid_cfg_open = false;
    }
    let mut open = app.liquid_cfg_open;
    if !open {
        return;
    }
    // 按当前皮肤/材质决定弹窗内容与标题：
    //  - 液态玻璃：全部 5 类（含专属光学/高光）；
    //  - 玻璃透镜 / 材质接管（材质皮肤）：主题、动效与性能、系统兼容（公用参数）；
    //  - 其它皮肤：动效与性能、系统兼容（完全通用参数，如显卡优先）。
    let skin = app.effective_skin();
    let is_liquid = skin == crate::model::Skin::Liquid;
    let glass_like = matches!(skin,
        crate::model::Skin::Liquid | crate::model::Skin::GlassLens | crate::model::Skin::PluginMaterial);
    let window_title = if is_liquid {
        crate::t!("extras.liquid_glass_settings")
    } else {
        crate::t!("extras.public_settings")
    };
    egui::Window::new(egui::RichText::new(window_title).size(14.0).strong())
        .open(&mut open)
        .collapsible(false).resizable(false).default_width(650.0)
        .show(ctx, |ui| {
            ui.set_min_width(610.0);
            settings_hint(ui, if is_liquid { crate::t!("liquid_cfg.intro") } else { crate::t!("liquid_cfg.public_intro") });
            ui.add_space(6.0);
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(118.0);
                    ui.spacing_mut().item_spacing.y = 4.0;
                    let mut sections: Vec<(u8, &'static str)> = Vec::new();
                    if is_liquid {
                        sections.push((0, crate::t!("liquid_cfg.appearance_theme")));
                        sections.push((1, crate::t!("liquid_cfg.optics")));
                        sections.push((2, crate::t!("liquid_cfg.highlights")));
                    } else if glass_like {
                        sections.push((0, crate::t!("liquid_cfg.appearance_theme")));
                    }
                    sections.push((3, crate::t!("liquid_cfg.animation")));
                    sections.push((4, crate::t!("liquid_cfg.system")));
                    if !sections.iter().any(|(tab, _)| *tab == app.liquid_cfg_tab) {
                        app.liquid_cfg_tab = sections[0].0;
                    }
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
                            ui.label(egui::RichText::new(crate::t!("extras.appearance_theme")).size(14.0).strong());
                            settings_hint(ui, crate::t!("liquid_cfg.theme_intro"));
                            ui.add_space(4.0);
                            settings_card(ui, |ui| {
                                // 预览形态只属于液态玻璃调参；玻璃透镜/材质皮肤的公用参数里不显示。
                                if is_liquid {
                                    let forms: [(bool, &str); 2] = [(false, crate::t!("liquid_cfg.expanded")), (true, crate::t!("liquid_cfg.collapsed"))];
                                    settings_control_row_right(ui, crate::t!("liquid_cfg.preview_form"), |ui| {
                                        settings_segmented(ui, &mut app.liquid_preview_collapsed, &forms, 62.0);
                                    });
                                    settings_hint(ui, crate::t!("liquid_cfg.preview_form_hint"));
                                    ui.add_space(6.0);
                                }
                                let themes: [(crate::model::LiquidTheme, &str); 3] = [
                                    (crate::model::LiquidTheme::Auto, crate::t!("liquid_cfg.auto")),
                                    (crate::model::LiquidTheme::Dark, crate::t!("liquid_cfg.dark")),
                                    (crate::model::LiquidTheme::Light, crate::t!("liquid_cfg.light")),
                                ];
                                let theme_before = app.settings.liquid_theme;
                                settings_control_row_right(ui, crate::t!("liquid_cfg.theme"), |ui| {
                                    settings_segmented(ui, &mut app.settings.liquid_theme, &themes, 52.0);
                                });
                                if theme_before != app.settings.liquid_theme { app.settings.save(); }
                                settings_hint(ui, crate::t!("liquid_cfg.theme_hint"));
                                ui.add_space(6.0);
                                let before = app.settings.liquid_shadow;
                                setting_row(ui, crate::t!("extras.island_shadow"), crate::t!("extras.layered_shadows_around_the_capsule_desc"), &mut app.settings.liquid_shadow);
                                if before != app.settings.liquid_shadow { app.settings.save(); }
                                settings_hint(ui, crate::t!("liquid_cfg.shadow_hint"));
                            });
                        }
                        1 => {
                            ui.label(egui::RichText::new(crate::t!("extras.optics_refraction")).size(14.0).strong());
                            settings_hint(ui, crate::t!("liquid_cfg.optics_intro"));
                            ui.add_space(4.0);
                            settings_card(ui, |ui| {
                                liquid_cfg_slider(ui, crate::t!("liquid_cfg.morph"), &mut app.settings.liquid_morph, 0.0..=3.0, 1.0, 2, 0.005, crate::t!("liquid_cfg.morph_hint"));
                                ui.add_space(6.0);
                                liquid_cfg_slider(ui, crate::t!("liquid_cfg.refraction"), &mut app.settings.liquid_refract_px, 0.0..=120.0, 48.0, 0, 0.05, crate::t!("liquid_cfg.refraction_hint"));
                                ui.add_space(6.0);
                                liquid_cfg_slider(ui, crate::t!("liquid_cfg.chroma"), &mut app.settings.liquid_chroma_px, 0.0..=30.0, 8.0, 0, 0.05, crate::t!("liquid_cfg.chroma_hint"));
                                ui.add_space(6.0);
                                liquid_cfg_slider(ui, crate::t!("liquid_cfg.blur"), &mut app.settings.liquid_blur_px, 0.0..=20.0, 1.5, 1, 0.05, crate::t!("liquid_cfg.blur_hint"));
                                ui.add_space(6.0);
                                liquid_cfg_slider(ui, crate::t!("liquid_cfg.band"), &mut app.settings.liquid_band_px, 10.0..=140.0, 87.0, 0, 0.5, crate::t!("liquid_cfg.band_hint"));
                            });
                        }
                        2 => {
                            ui.label(egui::RichText::new(crate::t!("extras.highlights_edges")).size(14.0).strong());
                            settings_hint(ui, crate::t!("liquid_cfg.highlights_intro"));
                            ui.add_space(4.0);
                            settings_card(ui, |ui| {
                                liquid_cfg_slider(ui, crate::t!("liquid_cfg.edge_opacity"), &mut app.settings.liquid_edge_op, 0.0..=1.0, 0.90, 2, 0.005, crate::t!("liquid_cfg.edge_opacity_hint"));
                                ui.add_space(6.0);
                                settings_control_row(ui, crate::t!("liquid_cfg.light_mode"), 58.0, |ui| {
                                    let mut mode = app.settings.liquid_light_mode;
                                    let mut changed = false;
                                    let resp = ui.horizontal(|ui| {
                                        changed = settings_segmented(ui, &mut mode, &[(0.0, crate::t!("liquid_cfg.directional")), (1.0, crate::t!("liquid_cfg.rim_light"))], 60.0);
                                    }).response;
                                    if changed { app.settings.liquid_light_mode = mode; ui.ctx().request_repaint(); }
                                    resp
                                });
                                settings_hint(ui, crate::t!("liquid_cfg.light_mode_hint"));
                            });
                        }
                        3 => {
                            ui.label(egui::RichText::new(crate::t!("extras.animation_performance")).size(14.0).strong());
                            settings_hint(ui, crate::t!("liquid_cfg.animation_intro"));
                            ui.add_space(4.0);
                            settings_card(ui, |ui| {
                                liquid_cfg_slider(ui, crate::t!("liquid_cfg.spring"), &mut app.settings.liquid_spring, 0.2..=3.0, 2.0, 2, 0.005, crate::t!("liquid_cfg.spring_hint"));
                                ui.add_space(6.0);
                                liquid_cfg_slider(ui, crate::t!("liquid_cfg.damping"), &mut app.settings.liquid_zeta, 0.1..=1.0, 0.5, 2, 0.005, crate::t!("liquid_cfg.damping_hint"));
                                ui.add_space(6.0);
                                liquid_cfg_slider_u8(ui, crate::t!("liquid_cfg.idle_fps"), &mut app.settings.liquid_idle_fps, 1..=30, 15, crate::t!("liquid_cfg.idle_fps_hint"));
                                ui.add_space(6.0);
                                let before = app.settings.liquid_deep_sleep;
                                setting_row(ui, crate::t!("extras.deep_sleep_when_collapsed"), crate::t!("extras.drops_to_1_hz_after_2_minutes_of_full_rest_w_desc"), &mut app.settings.liquid_deep_sleep);
                                if before != app.settings.liquid_deep_sleep { app.settings.save(); }
                                settings_hint(ui, crate::t!("liquid_cfg.deep_sleep_hint"));
                            });
                        }
                        _ => {
                            ui.label(egui::RichText::new(crate::t!("extras.system_compatibility")).size(14.0).strong());
                            settings_hint(ui, crate::t!("liquid_cfg.system_intro"));
                            ui.add_space(4.0);
                            settings_card(ui, |ui| {
                                let before = app.settings.liquid_prefer_dgpu;
                                setting_row(ui, crate::t!("extras.prefer_discrete_gpu"), crate::t!("extras.prefer_the_discrete_gpu_for_liquid_glass_tak_desc"), &mut app.settings.liquid_prefer_dgpu);
                                if before != app.settings.liquid_prefer_dgpu { app.settings.save(); }
                                settings_hint(ui, crate::t!("liquid_cfg.dgpu_hint"));
                                let dgpu_boot = app.opts.liquid_prefer_dgpu_boot;
                                if app.settings.liquid_prefer_dgpu != dgpu_boot {
                                    ui.horizontal(|ui| {
                                        ui.label(egui::RichText::new(crate::t!("extras.takes_effect_after_restarting_daozai")).size(12.0).color(Color32::from_rgb(230, 150, 40)));
                                        if ui.button(crate::t!("liquid_cfg.restart_now")).clicked() { app.pending.push(crate::app::Cmd::RestartApp); }
                                    });
                                }
                                // 捕获鼠标指针只对走 WGC 抓屏的玻璃类皮肤/材质有意义。
                                if glass_like {
                                    ui.add_space(6.0);
                                    let before = app.settings.liquid_cursor_capture;
                                    setting_row(ui, crate::t!("extras.capture_mouse_cursor"), crate::t!("extras.let_wgc_draw_the_desktop_cursor_into_the_gla_desc"), &mut app.settings.liquid_cursor_capture);
                                    if before != app.settings.liquid_cursor_capture { app.settings.save(); }
                                    settings_hint(ui, crate::t!("liquid_cfg.cursor_hint"));
                                }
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
    egui::Window::new(egui::RichText::new(crate::t!("extras.liquid_glass_settings")).size(14.0).strong())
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
                                setting_row(ui,crate::t!("extras.prefer_discrete_gpu"),crate::t!("extras.prefer_the_discrete_gpu_for_liquid_glass_tak_desc"),&mut app.settings.liquid_prefer_dgpu);
                                if before!=app.settings.liquid_prefer_dgpu {app.settings.save();}
                                settings_hint(ui,"混合显卡机器建议开启：启动时会枚举 DXGI 适配器，跳过软件显卡，优先使用独立显存更大的显卡；没有独显时自动回退默认显卡");
                                // 与启动期开关一致：改了重启才生效的设置就直接给「立即重启」。
                                // 启动值由 main.rs 写进环境变量（建窗前快照），无需额外字段。
                                let dgpu_boot=app.opts.liquid_prefer_dgpu_boot;
                                if app.settings.liquid_prefer_dgpu!=dgpu_boot {
                                    ui.horizontal(|ui|{
                                        ui.label(egui::RichText::new(crate::t!("extras.discrete_gpu_preference_takes_effect_after_r")).size(12.0).color(Color32::from_rgb(230,150,40)));
                                        if ui.button("立即重启").clicked(){app.pending.push(crate::app::Cmd::RestartApp);}
                                    });
                                }
                                ui.separator();
                                let before=app.settings.liquid_deep_sleep;
                                setting_row(ui,crate::t!("extras.deep_sleep_when_collapsed"),crate::t!("extras.drops_to_1_hz_after_2_minutes_of_full_rest_w_desc"),&mut app.settings.liquid_deep_sleep);
                                if before!=app.settings.liquid_deep_sleep {app.settings.save();}
                                settings_hint(ui,"默认开；省电可保持开启");
                                ui.separator();
                                let before=app.settings.liquid_shadow;
                                setting_row(ui,crate::t!("extras.island_shadow"),crate::t!("extras.layered_shadows_around_the_capsule_desc"),&mut app.settings.liquid_shadow);
                                if before!=app.settings.liquid_shadow {app.settings.save();}
                                settings_hint(ui,"默认开；浅色壁纸上比较明显，关掉外围更干净");
                                ui.separator();
                                let before=app.settings.liquid_cursor_capture;
                                setting_row(ui,crate::t!("extras.capture_mouse_cursor"),crate::t!("extras.let_wgc_draw_the_desktop_cursor_into_the_gla_desc"),&mut app.settings.liquid_cursor_capture);
                                if before!=app.settings.liquid_cursor_capture {app.settings.save();}
                                settings_hint(ui,"默认关；开启后光标可能污染液态玻璃的主题取色与白边亮度");
                                ui.separator();
                                settings_control_row(ui,"形变强度",56.0,|ui|{
                                    ui.horizontal(|ui|{
                                        ui.spacing_mut().slider_width=180.0;
                                        ui.add(egui::Slider::new(&mut app.settings.liquid_morph,0.0..=3.0).fixed_decimals(2));
                                        if ui.add_enabled((app.settings.liquid_morph-1.0).abs()>0.001,egui::Button::new(crate::t!("extras.reset"))).clicked(){app.settings.liquid_morph=1.0;}
                                    }).response
                                });
                                settings_hint(ui,"展开/折叠瞬间边缘折射的增强倍数；0 = 关闭，默认 1.0");
                                ui.separator();
                                settings_control_row(ui,"折射强度",56.0,|ui|{
                                    ui.horizontal(|ui|{
                                        ui.spacing_mut().slider_width=180.0;
                                        ui.add(egui::Slider::new(&mut app.settings.liquid_refract_px,0.0..=120.0).fixed_decimals(0));
                                        if ui.add_enabled((app.settings.liquid_refract_px-48.0).abs()>0.05,egui::Button::new(crate::t!("extras.reset"))).clicked(){app.settings.liquid_refract_px=48.0;}
                                    }).response
                                });
                                settings_hint(ui,"边缘处背景被弯折的像素数（默认 48）；调大像更厚的透镜，调小更平");
                                ui.separator();
                                settings_control_row(ui,"色散强度",56.0,|ui|{
                                    ui.horizontal(|ui|{
                                        ui.spacing_mut().slider_width=180.0;
                                        ui.add(egui::Slider::new(&mut app.settings.liquid_chroma_px,0.0..=30.0).fixed_decimals(0));
                                        if ui.add_enabled((app.settings.liquid_chroma_px-8.0).abs()>0.05,egui::Button::new(crate::t!("extras.reset"))).clicked(){app.settings.liquid_chroma_px=8.0;}
                                    }).response
                                });
                                settings_hint(ui,"红蓝彩边的强度，红蓝实际分离是它的两倍（默认 8；锐利抓屏在字边更容易出彩边）；0 = 关掉色散");
                                ui.separator();
                                settings_control_row(ui,"内部模糊",56.0,|ui|{
                                    ui.horizontal(|ui|{
                                        ui.spacing_mut().slider_width=180.0;
                                        ui.add(egui::Slider::new(&mut app.settings.liquid_blur_px,0.0..=20.0).fixed_decimals(1));
                                        if ui.add_enabled((app.settings.liquid_blur_px-1.5).abs()>0.05,egui::Button::new(crate::t!("extras.reset"))).clicked(){app.settings.liquid_blur_px=1.5;}
                                    }).response
                                });
                                settings_hint(ui,"0=透明；默认 1.5，小模糊；4~6 过渡到磨砂，最大 20");
                                ui.separator();
                                settings_control_row(ui,"折射带宽",56.0,|ui|{
                                    ui.horizontal(|ui|{
                                        ui.spacing_mut().slider_width=180.0;
                                        ui.add(egui::Slider::new(&mut app.settings.liquid_band_px,10.0..=140.0).fixed_decimals(0));
                                        if ui.add_enabled((app.settings.liquid_band_px-87.0).abs()>0.5,egui::Button::new(crate::t!("extras.reset"))).clicked(){app.settings.liquid_band_px=87.0;}
                                    }).response
                                });
                                settings_hint(ui,"折射从边缘往里延伸多深（默认 87）；小 = 只有边缘一圈在弯，大 = 大半块面板都在弯");
                                } else if app.liquid_cfg_tab == 1 {
                                ui.separator();
                                settings_control_row(ui,"白边亮度",56.0,|ui|{
                                    ui.horizontal(|ui|{
                                        ui.spacing_mut().slider_width=180.0;
                                        ui.add(egui::Slider::new(&mut app.settings.liquid_edge_op,0.0..=1.0).fixed_decimals(2));
                                        if ui.add_enabled((app.settings.liquid_edge_op-0.90).abs()>0.005,egui::Button::new(crate::t!("extras.reset"))).clicked(){app.settings.liquid_edge_op=0.90;}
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
                                        if ui.add_enabled((app.settings.liquid_spring-2.0).abs()>0.005,egui::Button::new(crate::t!("extras.reset"))).clicked(){app.settings.liquid_spring=2.0;}
                                    }).response
                                });
                                settings_hint(ui,"控件果冻回弹的快慢（默认 2.0）：调大弹得更快，调小更柔更缓");
                                ui.separator();
                                settings_control_row(ui,"阻尼比",56.0,|ui|{
                                    ui.horizontal(|ui|{
                                        ui.spacing_mut().slider_width=180.0;
                                        ui.add(egui::Slider::new(&mut app.settings.liquid_zeta,0.1..=1.0).fixed_decimals(2));
                                        if ui.add_enabled((app.settings.liquid_zeta-0.5).abs()>0.005,egui::Button::new(crate::t!("extras.reset"))).clicked(){app.settings.liquid_zeta=0.5;}
                                    }).response
                                });
                                settings_hint(ui,"入场回弹的「收劲」（默认 0.5）：调小会来回弹跳几下、更 Q 弹，1.0 = 不弹跳直接到位；按压反馈固定为不过冲，不受这里影响");
                                ui.separator();
                                settings_control_row(ui,"静止刷新率",56.0,|ui|{
                                    ui.horizontal(|ui|{
                                        ui.spacing_mut().slider_width=180.0;
                                        ui.add(egui::Slider::new(&mut app.settings.liquid_idle_fps,1..=30).fixed_decimals(0));
                                        if ui.add_enabled(app.settings.liquid_idle_fps!=15,egui::Button::new(crate::t!("extras.reset"))).clicked(){app.settings.liquid_idle_fps=15;}
                                    }).response
                                });
                                settings_hint(ui,"无悬停、无动画时的重绘帧率（默认 15）：调低更省电，但壁纸/窗口变化时玻璃背景跟得越慢；30 = 静止不降档");
                                }
                });
            });
    app.liquid_cfg_open = open;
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
    ui.label(egui::RichText::new(crate::t!("extras.daozai_custom_edition")).size(15.0).strong());
    ui.add_space(4.0);
    ui.label(
        egui::RichText::new(crate::t!("extras.this_project_is_a_deep_custom_build_by_cayww"))
            .size(12.0),
    );
    ui.add_space(3.0);
    if ui.link("github.com/cayww/daozai-custom").clicked() {
        open("https://github.com/cayww/daozai-custom"); ui.ctx().request_repaint();
    }
    ui.add_space(6.0);
    ui.label(
        egui::RichText::new(crate::t!("extras.update_checks_and_release_packages_come_from"))
            .size(11.0)
            .color(ui.visuals().weak_text_color()),
    );
    if ui.link("github.com/Renly1994/xiaotang-daozai").clicked() {
        open("https://github.com/Renly1994/xiaotang-daozai"); ui.ctx().request_repaint();
    }
}
/// 侧栏：一项就是一页，不再有页内子标签。专注与健康（2、3）、待办与置物（4、5）各合成一页；关于固定左下角。
/// 第四列是这一项之前的分组标题。[daozai-custom] 用 t! 而非裸中文，英文界面下侧栏也能切换语言。
fn settings_groups() -> Vec<(&'static str, usize, usize, &'static str)> {
    let mut groups = vec![
        (crate::t!("settings_sidebar.general"), 0, 0, crate::t!("settings_sidebar.daozai")),
        (crate::t!("local_ui.appearance"), SETTINGS_TAB_APPEARANCE, SETTINGS_TAB_APPEARANCE, ""),
        (crate::t!("settings_sidebar.position"), SETTINGS_TAB_POSITION, SETTINGS_TAB_POSITION, ""),
        (crate::t!("local_ui.pages"), SETTINGS_TAB_PAGES, SETTINGS_TAB_PAGES, ""),
        (crate::t!("resident_settings.music"), 1, 1, crate::t!("settings_sidebar.features")),
        (crate::t!("settings_sidebar.focus_health"), 2, 3, ""),
        (crate::t!("local_ui.tasks_and_shelf"), 4, 5, ""),
        (crate::t!("settings_sidebar.notifications"), 6, 6, ""),
        (crate::t!("local_ui.mail"), 7, 7, ""),
        // [daozai-custom] 对齐上游：侧栏功能页顺序跟 page_order 走，默认顺序里
        // AI 额度（PAGE_NAMES[6]→tab 11）在日程（PAGE_NAMES[7]→tab 8）之前。
        (crate::t!("local_ui.ai_quota"), 11, 11, ""),
        (crate::t!("settings_sidebar.calendar"), 8, 8, ""),
        (crate::t!("extras.weather"), 12, 12, ""),
        // [daozai-custom] 对齐上游侧栏顺序：时光岛排在天气与系统性能之间。
        (crate::t!("time_island.name"), SETTINGS_TAB_TIME_ISLAND, SETTINGS_TAB_TIME_ISLAND, ""),
        (crate::t!("resident_settings.system_performance"), SETTINGS_TAB_PERFORMANCE, SETTINGS_TAB_PERFORMANCE, ""),
        (crate::t!("local_ui.wireless"), SETTINGS_TAB_WIRELESS, SETTINGS_TAB_WIRELESS, ""),
    ];
    #[cfg(feature="sdk-js")]
    groups.push((crate::t!("local_ui.plugin"), SETTINGS_TAB_PLUGINS, SETTINGS_TAB_PLUGINS, crate::t!("settings_sidebar.customization")));
    groups.push((crate::t!("settings_sidebar.about"), 9, 9, ""));
    groups.push((crate::t!("settings_sidebar.custom_integrations"), SETTINGS_TAB_CUSTOM, SETTINGS_TAB_CUSTOM, ""));
    groups
}
/// 分页标题；合并页（3→2、5→4）显示合并后的名字。
fn settings_tab_title(tab: usize) -> &'static str {
    settings_groups().into_iter()
        .find(|(_, start, end, _)| (*start..=*end).contains(&tab))
        .map_or_else(|| crate::t!("settings_sidebar.general"), |g| g.0)
}


/// 「浏览器下载」卡片：始终显示安装指引（打开浏览器扩展页和扩展文件夹、复制路径）。
/// Chrome/Edge 从 33 版起封死了本地扩展的静默安装，只能开发者模式加载，所以做成引导而非自动装。
/// 注：不做「已连接」状态检测——桥进程只在下载进行时才被浏览器拉起，平时检测恒为未连接，没有意义。
#[cfg(windows)]
pub(crate) fn bridge_card_body(app: &mut App, ctx: &egui::Context, ui: &mut egui::Ui) {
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
    ui.label(crate::t!("extras.browser_downloads_are_supported_on_windows_o"));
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

pub(crate) fn phone_link_installed() -> bool {
    #[cfg(test)]
    return false;
    #[cfg(not(test))]
    {
        let Some(base) = std::env::var_os("LOCALAPPDATA") else { return false; };
        std::path::Path::new(&base).join(r"Packages\Microsoft.YourPhone_8wekyb3d8bbwe").is_dir()
    }
}

/// 返回 (是否已连接, 设备名)。测试构建不读真实手机数据，保证布局测试确定性。
pub(crate) fn phone_link_snapshot() -> (bool, String) {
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

pub(crate) fn settings_page_icon(page: usize) -> egui::ImageSource<'static> {
    use crate::page_registry::*;
    let (name, bytes): (&str, &'static [u8]) = match page {
        MUSIC_PAGE => (
            "music",
            include_bytes!("../../../assets/settings-icons/system/music.svg"),
        ),
        FOCUS_PAGE => (
            "focus",
            include_bytes!("../../../assets/settings-icons/system/focus.svg"),
        ),
        WATER_PAGE => (
            "health",
            include_bytes!("../../../assets/settings-icons/system/health.svg"),
        ),
        SHELF_PAGE => (
            "shelf",
            include_bytes!("../../../assets/settings-icons/system/shelf.svg"),
        ),
        TODO_PAGE => (
            "tasks",
            include_bytes!("../../../assets/settings-icons/system/tasks.svg"),
        ),
        MAIL_PAGE => (
            "mail",
            include_bytes!("../../../assets/settings-icons/system/mail.svg"),
        ),
        QUOTA_PAGE => (
            "quota",
            include_bytes!("../../../assets/settings-icons/system/quota.svg"),
        ),
        CALENDAR_PAGE => (
            "calendar",
            include_bytes!("../../../assets/settings-icons/system/calendar.svg"),
        ),
        // [daozai-custom] 对齐上游：这两页原来落到 `_` 分支被当成天气，页头大图标错了。
        PERFORMANCE_PAGE => (
            "performance",
            include_bytes!("../../../assets/settings-icons/system/performance.svg"),
        ),
        BLUETOOTH_PAGE => (
            "wireless",
            include_bytes!("../../../assets/device-icons/bluetooth-linear.svg"),
        ),
        TIME_ISLAND_PAGE => (
            "time-island",
            include_bytes!("../../../assets/settings-icons/system/time-island.svg"),
        ),
        _ => (
            "weather",
            include_bytes!("../../../assets/settings-icons/system/weather.svg"),
        ),
    };
    egui::ImageSource::Bytes {
        uri: format!("bytes://settings-header-{name}.svg").into(),
        bytes: bytes.into(),
    }
}
