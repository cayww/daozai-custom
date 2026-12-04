//! 五个页面：音乐 → 专注 → 饮水 → 置物 → 待办。
//! 坐标全部是面板局部逻辑点（419×140），文字 y 是基线。

use crate::anim::{self, lerp, smoothstep, Spring};
use crate::app::{App, Cmd, Ctl, Env, Phase};
use crate::mail;
use crate::paint::{self, capsule, mix, Card, H};
use crate::smtc::Transport;
use crate::theme::{self, size, W};
use eframe::egui::{self, Color32, Pos2, Rect};
use std::f32::consts::{FRAC_PI_2, TAU};

/// 剪贴板分栏一屏显示的条数。
pub(crate) const CLIP_ROWS: usize = 4;
pub(crate) const MUSIC_VOLUME_RECT: Rect = Rect::from_min_max(Pos2::new(345.0,6.0),Pos2::new(389.0,104.0));
/// 网页视频收起态专用配色：冷色进度环与更小的播放图标，和音乐页区分开。
const VIDEO_RING: Color32 = Color32::from_rgb(58, 96, 124);
const VIDEO_ACCENT: Color32 = theme::CYAN;

/// 待办右栏一行文字的排版：单行 22px、双行 33px。标签只占第一行，续行用满宽。
struct TodoRowText {
    lines: Vec<String>,
    tag: String,
}

impl TodoRowText {
    fn new(c: &Card, item: &crate::model::TodoItem) -> Self {
        let tag = c.fit(&crate::model::repeat_tag(item.repeat), size::TINY, W::Regular, 56.0);
        let tag_width = if tag.is_empty() { 0.0 } else { c.text_w(&tag, size::TINY, W::Regular) + 6.0 };
        let mut lines = c.wrap(&item.text, size::BODY, W::Regular, 104.0 - tag_width, 2);
        if lines.len() == 2 {
            lines.truncate(1);
            let first = &mut lines[0];
            let rest = &item.text[first.len()..];
            if rest.starts_with(['，','。','、','；','：','！','？','）','》','】','”','’']) && first.chars().nth(1).is_some() {
                first.pop();
            } else if first.ends_with(|c: char| c.is_ascii_alphanumeric()) && rest.starts_with(|c: char| c.is_ascii_alphanumeric()) {
                if let Some(space) = first.rfind(' ') { first.truncate(space + 1); }
            }
            let rest = &item.text[first.len()..];
            let second = c.wrap(rest.strip_prefix('\n').unwrap_or(rest), size::BODY, W::Regular, 104.0, 2);
            if let Some(line) = second.first() {
                lines.push(if second.len() == 1 { line.clone() } else { c.fit(&format!("{line}…"), size::BODY, W::Regular, 104.0) });
            }
        }
        Self { lines, tag }
    }

    fn height(&self) -> f32 {
        if self.lines.len() > 1 { 33.0 } else { 22.0 }
    }
}

fn mmss(secs: f64) -> String {
    let s = secs.max(0.0) as u64;
    format!("{:02}:{:02}", s / 60, s % 60)
}

/// 由标题生成稳定的封面渐变色。
fn cover_colors(title: &str) -> (Color32, Color32) {
    let mut h: u64 = 1469598103934665603;
    for b in title.bytes() {
        h = (h ^ b as u64).wrapping_mul(1099511628211);
    }
    let palette = [
        (Color32::from_rgb(255, 94, 98), Color32::from_rgb(255, 153, 102)),
        (Color32::from_rgb(86, 204, 242), Color32::from_rgb(47, 128, 237)),
        (Color32::from_rgb(168, 85, 247), Color32::from_rgb(236, 72, 153)),
        (Color32::from_rgb(52, 211, 153), Color32::from_rgb(16, 120, 200)),
        (Color32::from_rgb(251, 191, 36), Color32::from_rgb(239, 68, 68)),
    ];
    palette[(h % palette.len() as u64) as usize]
}

mod content_clipboard;
mod content_focus;
mod content_mail;
mod content_media;
mod content_shelf;
mod content_todo;

impl App {
    // ================= 饮水 =================
    fn next_hint(&self, env: &Env) -> String {
        Self::clock_after(env, self.settings.water_minutes as f64 * 60.0 - (self.t - self.last_reminder))
    }

}
