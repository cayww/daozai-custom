//! 控件几何单一来源：面板局部逻辑坐标的矩形与圆角。
//!
//! 以前同一颗控件的坐标在两处各写一遍 —— `app_ctl.rs::ctl_geom_for`（GPU 控件透镜 /
//! 材质几何）与各页面的绘制代码（`ControlKit` 调用处）。改布局时要两边一起改，漏改就会
//! 「玻璃错开自己的图标」。现在两处都从这里取：
//!
//! - 静态控件：[`static_geom`]（矩形与圆角不随 App 状态变）；
//! - 随布局参数 / 状态变化的控件：专用函数（[`media_disc`]、[`nav_disc`]、[`seek_knob`]、
//!   [`mail_account`]、[`mail_tab`]、[`mail_tab_segment`]、[`cal_reminder`]）。
//!
//! 本模块只负责「几何长什么样」；某个控件当前是否存在（在不在当前页、有没有数据、
//! 二级页/编辑器/通知页是否接管）仍由 `App::ctl_geom_for` 判断。

use crate::core::ctl::Ctl;
use eframe::egui::{Pos2, Rect, Vec2};

/// 媒体圆钮的玻璃透镜半径（普通皮肤前景用 12.5 的悬停圈，见 [`media_disc`]）。
pub(crate) const MEDIA_CTL_R: f32 = 11.5;
/// 翻页箭头玻璃圆角半径。
pub(crate) const NAV_CTL_R: f32 = 12.0;
/// 普通皮肤前景翻页箭头的实心圆半径。
pub(crate) const NAV_FLAT_R: f32 = 9.0;

fn disc(x: f32, y: f32, r: f32) -> (Rect, f32) {
    (Rect::from_center_size(Pos2::new(x, y), Vec2::splat(r * 2.0)), r)
}

fn rect(x: f32, y: f32, w: f32, h: f32, r: f32) -> (Rect, f32) {
    (Rect::from_min_size(Pos2::new(x, y), Vec2::new(w, h)), r)
}

/// 专注页「专注 / 休息」分段按钮（x 固定锚点 148 / 292，88×25，圆角 12.5）。
pub(crate) fn focus_tab(focus: bool) -> (Rect, f32) {
    let x = if focus { 148.0 } else { 292.0 };
    rect(x, 94.0, 88.0, 25.0, 12.5)
}

/// 媒体页圆钮（歌词 / 上一首 / 播放 / 下一首 / 音量）的圆心；`y` 均为 118。
pub(crate) fn media_center(ctl: Ctl) -> Option<(f32, f32)> {
    let x = match ctl {
        Ctl::Lyric => 74.0,
        Ctl::Prev => 162.0,
        Ctl::Play => 210.5,
        Ctl::Next => 258.0,
        Ctl::Volume => 367.0,
        _ => return None,
    };
    Some((x, 118.0))
}

/// 媒体页圆钮的透镜几何：`glassy` 时半径 11.5（玻璃透镜），普通皮肤前景半径 12.5。
pub(crate) fn media_disc(ctl: Ctl, glassy: bool) -> Option<(Rect, f32)> {
    let (x, y) = media_center(ctl)?;
    let r = if glassy { MEDIA_CTL_R } else { 12.5 };
    Some(disc(x, y, r))
}

/// 翻页箭头圆心（左侧 21 / 右侧 398，y 由 `App::nav_arrow_y` 给）。
pub(crate) fn nav_center(right: bool, arrow_y: f32) -> Pos2 {
    Pos2::new(if right { 398.0 } else { 21.0 }, arrow_y)
}

/// 翻页箭头几何：玻璃前景半径 12，普通皮肤前景是半径 9 的实心圆。
pub(crate) fn nav_disc(right: bool, arrow_y: f32, glassy: bool) -> (Rect, f32) {
    let r = if glassy { NAV_CTL_R } else { NAV_FLAT_R };
    let p = nav_center(right, arrow_y);
    disc(p.x, p.y, r)
}

/// 进度条圆钮：`x, y` 为当前播放位置（`App::seek_geom` 给出）。
/// 玻璃前景是按 LiquidGlass-Pack-v2 的横向小胶囊 28×20、拖动时 ×(1+0.9·sp) 放大成放大镜；
/// 普通皮肤前景是半径 4.5 的小圆点（拖动也不放大）。
pub(crate) fn seek_knob(x: f32, y: f32, glassy: bool, sp: f32) -> (Rect, f32) {
    if !glassy {
        return (Rect::from_center_size(Pos2::new(x, y), Vec2::splat(9.0)), 4.5);
    }
    let k = 1.0 + 0.9 * sp.clamp(0.0, 1.0);
    (Rect::from_center_size(Pos2::new(x, y), Vec2::new(28.0 * k, 20.0 * k)), 10.0 * k)
}

/// 邮件页「全部账号」筛选 chip（圆角 6 的圆角块，不是胶囊）；坐标来自 `App::mail_filter_layout`。
pub(crate) fn mail_account(acct_x: f32, acct_w: f32) -> (Rect, f32) {
    rect(acct_x, 33.0, acct_w, 19.0, 6.0)
}

/// 邮件页「全部/未读」分段命中区与选中底片；`i`：0=全部，1=未读。
pub(crate) fn mail_tab_segment(list_x: f32, tab_w: f32, tab_gap: f32, i: usize) -> (Rect, f32) {
    rect(list_x + i as f32 * (tab_w + tab_gap), 33.0, tab_w, 19.0, 6.0)
}

/// 邮件页滑动指示器透镜（MailTab）：随弹簧位置 `s` 滑动、速度拉伸 `st`、按压果冻 `sc`。
pub(crate) fn mail_tab(list_x: f32, tab_w: f32, tab_gap: f32, s: f32, st: f32, sc: f32) -> (Rect, f32) {
    let w = tab_w * (1.0 + st) * sc;
    let h = (19.0 * (1.0 - st * 0.35) * sc).min(19.0);
    (
        Rect::from_center_size(Pos2::new(list_x + tab_w / 2.0 + (tab_w + tab_gap) * s, 42.5), Vec2::new(w, h)),
        (h * 0.5).min(6.0),
    )
}

/// 日程编辑器提醒分段：全天 2 个 126 宽，否则 5 个 54 宽；`i` 越界返回 `None`。
pub(crate) fn cal_reminder(i: usize, all_day: bool) -> Option<(Rect, f32)> {
    let (count, width) = if all_day { (2usize, 126.0) } else { (5usize, 54.0) };
    if i >= count {
        return None;
    }
    let x = 86.0 + i as f32 * (width + 3.0);
    Some(rect(x, 136.0, width, 21.0, 10.5))
}

/// 不依赖 App 状态的静态控件几何；动态/依布局参数而变的控件返回 `None`（用上面的专用函数）。
pub(crate) fn static_geom(ctl: Ctl) -> Option<(Rect, f32)> {
    Some(match ctl {
        Ctl::Gear => disc(394.0, 18.0, 13.0),
        Ctl::IslandLyrics => rect(279.0, 108.0, 68.0, 20.0, 10.0),
        Ctl::Focus => focus_tab(true),
        Ctl::Rest => focus_tab(false),
        Ctl::QuotaAdd => rect(43.0, 92.0, 94.0, 24.0, 12.0),
        Ctl::CalAdd => rect(101.0, 9.0, 46.0, 18.0, 9.0),
        Ctl::CalAllDay => rect(294.0, 72.0, 76.0, 21.0, 10.5),
        Ctl::CalDelete => rect(43.0, 188.0, 82.0, 22.0, 11.0),
        Ctl::CalCancel => rect(224.0, 188.0, 64.0, 22.0, 11.0),
        Ctl::CalSave => rect(298.0, 188.0, 72.0, 22.0, 11.0),
        Ctl::MailSetup => rect(42.0, 88.0, 84.0, 26.0, 13.0),
        Ctl::FocusReset => disc(329.0, 50.0, 11.0),
        Ctl::FocusMinus0 => rect(131.0, 53.0, 27.0, 19.0, 9.5),
        Ctl::FocusPlus0 => rect(255.0, 53.0, 27.0, 19.0, 9.5),
        Ctl::FocusMinus1 => rect(131.0, 76.0, 27.0, 19.0, 9.5),
        Ctl::FocusPlus1 => rect(255.0, 76.0, 27.0, 19.0, 9.5),
        Ctl::HealthSettings => rect(111.0, 98.0, 66.0, 25.0, 12.5),
        Ctl::WaterDrink | Ctl::SitStand => rect(43.0, 98.0, 62.0, 25.0, 12.5),
        Ctl::TodoAdd => rect(326.0, 34.0, 45.0, 18.0, 9.0),
        Ctl::WeatherSolar => rect(300.0, 77.0, 84.0, 34.0, 9.0),
        Ctl::WeatherBack => rect(34.0, 37.0, 76.0, 19.0, 9.5),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect::from_min_size(Pos2::new(x, y), Vec2::new(w, h))
    }

    #[test]
    fn static_geometry_matches_the_old_hardcoded_table() {
        assert_eq!(static_geom(Ctl::Gear), Some((r(381.0, 5.0, 26.0, 26.0), 13.0)));
        assert_eq!(static_geom(Ctl::IslandLyrics), Some((r(279.0, 108.0, 68.0, 20.0), 10.0)));
        assert_eq!(static_geom(Ctl::Focus), Some((r(148.0, 94.0, 88.0, 25.0), 12.5)));
        assert_eq!(static_geom(Ctl::Rest), Some((r(292.0, 94.0, 88.0, 25.0), 12.5)));
        assert_eq!(static_geom(Ctl::QuotaAdd), Some((r(43.0, 92.0, 94.0, 24.0), 12.0)));
        assert_eq!(static_geom(Ctl::CalAdd), Some((r(101.0, 9.0, 46.0, 18.0), 9.0)));
        assert_eq!(static_geom(Ctl::CalAllDay), Some((r(294.0, 72.0, 76.0, 21.0), 10.5)));
        assert_eq!(static_geom(Ctl::CalDelete), Some((r(43.0, 188.0, 82.0, 22.0), 11.0)));
        assert_eq!(static_geom(Ctl::CalCancel), Some((r(224.0, 188.0, 64.0, 22.0), 11.0)));
        assert_eq!(static_geom(Ctl::CalSave), Some((r(298.0, 188.0, 72.0, 22.0), 11.0)));
        assert_eq!(static_geom(Ctl::MailSetup), Some((r(42.0, 88.0, 84.0, 26.0), 13.0)));
        assert_eq!(static_geom(Ctl::FocusReset), Some((r(318.0, 39.0, 22.0, 22.0), 11.0)));
        assert_eq!(static_geom(Ctl::FocusMinus0), Some((r(131.0, 53.0, 27.0, 19.0), 9.5)));
        assert_eq!(static_geom(Ctl::FocusPlus0), Some((r(255.0, 53.0, 27.0, 19.0), 9.5)));
        assert_eq!(static_geom(Ctl::FocusMinus1), Some((r(131.0, 76.0, 27.0, 19.0), 9.5)));
        assert_eq!(static_geom(Ctl::FocusPlus1), Some((r(255.0, 76.0, 27.0, 19.0), 9.5)));
        assert_eq!(static_geom(Ctl::HealthSettings), Some((r(111.0, 98.0, 66.0, 25.0), 12.5)));
        assert_eq!(static_geom(Ctl::WaterDrink), Some((r(43.0, 98.0, 62.0, 25.0), 12.5)));
        assert_eq!(static_geom(Ctl::SitStand), Some((r(43.0, 98.0, 62.0, 25.0), 12.5)));
        assert_eq!(static_geom(Ctl::TodoAdd), Some((r(326.0, 34.0, 45.0, 18.0), 9.0)));
        assert_eq!(static_geom(Ctl::WeatherSolar), Some((r(300.0, 77.0, 84.0, 34.0), 9.0)));
        assert_eq!(static_geom(Ctl::WeatherBack), Some((r(34.0, 37.0, 76.0, 19.0), 9.5)));
        // 动态/参数化控件不走静态表。
        assert_eq!(static_geom(Ctl::Seek), None);
        assert_eq!(static_geom(Ctl::MailTab), None);
        assert_eq!(static_geom(Ctl::CalRem0), None);
        assert_eq!(static_geom(Ctl::Prev), None);
        assert_eq!(static_geom(Ctl::NavL), None);
    }

    #[test]
    fn media_and_nav_geometry_follow_the_foreground_style() {
        assert_eq!(media_center(Ctl::Lyric), Some((74.0, 118.0)));
        assert_eq!(media_center(Ctl::Prev), Some((162.0, 118.0)));
        assert_eq!(media_center(Ctl::Play), Some((210.5, 118.0)));
        assert_eq!(media_center(Ctl::Next), Some((258.0, 118.0)));
        assert_eq!(media_center(Ctl::Volume), Some((367.0, 118.0)));
        assert_eq!(media_center(Ctl::Gear), None);
        // 玻璃前景半径 11.5，普通皮肤前景 12.5。
        let (glass, r) = media_disc(Ctl::Play, true).unwrap();
        assert_eq!(r, 11.5);
        assert_eq!(glass, Rect::from_center_size(Pos2::new(210.5, 118.0), Vec2::splat(23.0)));
        let (_, flat_r) = media_disc(Ctl::Play, false).unwrap();
        assert_eq!(flat_r, 12.5);
        // 翻页箭头：玻璃半径 12，普通皮肤前景半径 9 的实心圆。
        let (_, r) = nav_disc(false, 68.0, true);
        assert_eq!(r, 12.0);
        let (nav_r, r) = nav_disc(true, 68.0, false);
        assert_eq!(r, 9.0);
        assert_eq!(nav_r.center(), Pos2::new(398.0, 68.0));
        assert_eq!(nav_center(false, 68.0), Pos2::new(21.0, 68.0));
    }

    #[test]
    fn seek_knob_is_a_small_dot_on_plain_skins_and_a_magnifier_when_dragging() {
        let (dot, r) = seek_knob(100.0, 82.0, false, 1.0);
        assert_eq!((dot.size(), r), (Vec2::splat(9.0), 4.5), "普通皮肤前景是半径 4.5 的小圆点，拖动不放大");
        let (idle, r) = seek_knob(100.0, 82.0, true, 0.0);
        assert_eq!((idle.size(), r), (Vec2::new(28.0, 20.0), 10.0));
        let (drag, r) = seek_knob(100.0, 82.0, true, 1.0);
        assert!((drag.width() - 28.0 * 1.9).abs() < 1e-4 && (r - 19.0).abs() < 1e-4, "拖动时整体放大 1.9 倍");
    }

    #[test]
    fn mail_and_calendar_geometry_follow_their_layout_parameters() {
        assert_eq!(mail_account(182.0, 100.0), (r(182.0, 33.0, 100.0, 19.0), 6.0));
        let (seg0, _) = mail_tab_segment(36.0, 52.0, 4.0, 0);
        let (seg1, _) = mail_tab_segment(36.0, 52.0, 4.0, 1);
        assert_eq!(seg0, r(36.0, 33.0, 52.0, 19.0));
        assert_eq!(seg1, r(92.0, 33.0, 52.0, 19.0));
        // 指示器静止在第一段中心（36+26=62），圆角取 min(h/2, 6)=6。
        let (tab, tr) = mail_tab(36.0, 52.0, 4.0, 0.0, 0.0, 1.0);
        assert_eq!((tab.center(), tr), (Pos2::new(62.0, 42.5), 6.0));
        assert_eq!(tab.size(), Vec2::new(52.0, 19.0));
        // 提醒分段：全天 2 个 126 宽，非全天 5 个 54 宽。
        assert_eq!(cal_reminder(0, true), Some((r(86.0, 136.0, 126.0, 21.0), 10.5)));
        assert_eq!(cal_reminder(1, true), Some((r(215.0, 136.0, 126.0, 21.0), 10.5)));
        assert!(cal_reminder(2, true).is_none());
        assert_eq!(cal_reminder(4, false), Some((r(86.0 + 4.0 * 57.0, 136.0, 54.0, 21.0), 10.5)));
        assert!(cal_reminder(5, false).is_none());
    }
}
