//! 灵动岛主体：状态、悬停形变、切页、顶栏与公共层。与平台无关——
//! Windows 外壳（`main.rs`）和无窗口录制器（`daozai-record`）共用同一份代码。
//!
//! 时间一律来自 `Env::t`（秒），不直接读系统时钟，所以录屏可逐帧复现。

use crate::core::input::WheelAccumulator;
use crate::extras::{Alert, HealthReminder, PetState};
use crate::anim::{self, lerp, smoothstep, Spring};
use crate::bar_layout::{self as bar, Layout};
use crate::calendar;
use crate::glass;
use crate::lyrics;
use crate::mail;
use crate::model;
use crate::paint::{self, Card, H};
use crate::resident_date::ResidentDay;
use crate::shape;
use crate::smtc::NowPlaying;
use crate::theme::{self, size, W};
use eframe::egui::{self, Color32, Pos2, Rect, Vec2};
use std::cell::RefCell;

// 页面元数据统一放在 page_registry；这里再导出，保持既有 `crate::app::*` 调用点不变。
pub use crate::page_registry::{
    BLUETOOTH_PAGE, CALENDAR_PAGE, FOCUS_PAGE, MAIL_PAGE, MUSIC_PAGE, PAGE_NAMES, PAGE_SETTINGS_TABS,
    QUOTA_PAGE, SHELF_PAGE, TODO_PAGE, WATER_PAGE, WEATHER_PAGE, TIME_ISLAND_PAGE,
};
pub(crate) use crate::page_registry::{
    PAGE_NAMES_ENGLISH, PAGE_SHORTCUT_KEYS, PERFORMANCE_PAGE,
};
// 歌词状态类型已搬到 state/lyrics；这里再导出，保持 `crate::app::*` 调用点不变。
pub(crate) use crate::state::lyrics::{LyricSong, LyricsJob, LyricsState};
// GPU 控件槽位已搬到 core/ctl；这里再导出，保持 `crate::app::*` 调用点不变。
pub(crate) use crate::core::ctl::{Ctl, CTL_N};
// 每帧输入/输出协议已搬到 core/protocol；这里再导出，保持旧路径。
pub use crate::core::protocol::{Cmd, Env, NotificationSound};
// 帧输出协议已搬到 core/frame；这里再导出，保持旧路径。
pub use crate::core::frame::{blur_pieces, BlurPiece, FrameOut, GlassShape};

// 自研 winit 渲染循环不会替 egui 执行 PlatformOutput::commands 里的 OpenUrl
// （egui_winit 只处理光标/剪贴板）。hyperlink_to / ctx.open_url 产生的地址先放这里，
// 外壳每帧取走并交给系统默认浏览器，保证设置页里的反馈链接可用。
thread_local! {
    static OPEN_URL_QUEUE: RefCell<Vec<String>> = RefCell::new(Vec::new());
}

/// 从一次 egui pass 的 PlatformOutput.commands 中摘出 OpenUrl，避免 native 后端
/// 把它当普通命令丢掉。摘出后再由外壳统一打开浏览器。
pub fn drain_open_url_commands(commands: &mut Vec<egui::OutputCommand>) -> Vec<String> {
    let mut urls = Vec::new();
    commands.retain(|command| match command {
        egui::OutputCommand::OpenUrl(open) => {
            urls.push(open.url.clone());
            false
        }
        _ => true,
    });
    urls
}

/// 从一次 egui pass 的 PlatformOutput.commands 中摘出 CopyText。
/// 自研渲染循环不经过 egui-winit 的 arboard 剪贴板（未启用该特性，回退实现只在进程内），
/// 必须由外壳拿到文本后调用 `clipboard::copy_text` 写入系统剪贴板。
pub fn drain_copy_text_commands(commands: &mut Vec<egui::OutputCommand>) -> Vec<String> {
    let mut texts = Vec::new();
    commands.retain(|command| match command {
        egui::OutputCommand::CopyText(text) => {
            texts.push(text.clone());
            false
        }
        _ => true,
    });
    texts
}

/// 渲染层收到 egui OpenUrl 命令时调用（主视口与 immediate 子视口都走这里）。
pub fn queue_open_url(url: String) {
    OPEN_URL_QUEUE.with(|queue| queue.borrow_mut().push(url));
}

/// 外壳每帧取走待打开的网页地址。
pub fn take_open_urls() -> Vec<String> {
    OPEN_URL_QUEUE.with(|queue| std::mem::take(&mut *queue.borrow_mut()))
}

/// 提示停留时长：要够把最长的一句（重启失败说明）读完。
pub(crate) const TOAST_SECS: f32 = 6.0;
/// 收起且安静满这么多秒就回收一次工作集（`trim_working_set`）。
/// 实测收起后如果只等深休眠那 2 分钟，任务管理器里的内存会挂着不动；
/// 20 秒回收对交互没有可感代价（被触碰的页软缺页载回），数字却能立刻回落。
const WORKSET_IDLE: f64 = 20.0;
use std::collections::HashMap;
use std::path::PathBuf;
#[cfg(feature="sdk-js")]
use std::time::Duration;

// ---------- 几何（逻辑点；原版 125% 截图 ÷ 1.25） ----------
pub const PW: f32 = 419.0; // 展开面板宽
pub const PH: f32 = 140.0; // 展开面板高
/// 液态玻璃下音乐/视频页控制按钮（词/上一首/播放/下一首/音量）的玻璃圆盘半径。
/// 13.5 时圆盘下沿 131.5 会压到分页指示条上沿 130.8；缩到 11.5 留出约 1.3 点间隙。
/// pages.rs 的矢量兜底与这里的 GPU 透镜必须同值（ctl_geom 注释要求逐像素一致）。
pub(crate) const MEDIA_CTL_R: f32 = 11.5;
const NAV_ARROW_X: f32 = 21.0;
const NAV_ARROW_HIT_RADIUS: f32 = 13.0;
#[cfg(feature="sdk-js")]
pub(crate) const STATUS_BODY_MARGIN: f32 = NAV_ARROW_X + NAV_ARROW_HIT_RADIUS + 4.0;
/// 收起态视频与音乐槽同为 14 点，不再加宽；展开态「返回视频页」仍保留宽命中区。
pub(crate) const VIDEO_HIT_W: f32 = 132.0;
/// 久坐提醒的标题（通知按钮据此区分喝水提醒）。
pub const SIT_TITLE: &str = "该起来活动了";

pub(crate) const WEATHER_H: f32 = 232.0;
pub(crate) const CALENDAR_H: f32 = 216.0;
pub const BAR_W: f32 = 163.0; // 收起药丸宽
pub const BAR_H: f32 = 30.0; // 收起药丸高
pub(crate) const HUD_W: f32 = 260.0;
pub(crate) const LYRIC_BAR_W: f32 = 300.0;
// 歌词态左侧固定通道（手写 flex lane）：若干固定宽项 + 一块 flex:1 剩余区。
// 想调间距或往胶囊里加新图标，只改这几个常量和 lyric_lane()，不用翻绘制代码。
pub(crate) const LANE_PET_HALF: f32 = 24.0;   // 宠物表情贴图半宽（实际 48px）
pub(crate) const LANE_ART_GAP: f32 = 4.0;     // 封面右缘 → 宠物左缘
pub(crate) const LANE_TEXT_GAP: f32 = 4.0;    // 宠物右缘 → 歌词通道（硬余量，保证不重叠）
// 播放指示 5 根竖条以 content_width-21 为中心、向左占 7.8，左缘在 content_width-28.8；
// 42 = 文字与竖条之间留出约 13px 空隙，避免两者贴在一起。
pub(crate) const LANE_RIGHT_PAD: f32 = 48.0;  // 歌词通道右侧留给播放指示
// 歌词固定字号：放不下就横向滚动。
const LYRIC_BASE_SIZE: f32 = 11.0;
const SCROLL_DWELL: f32 = 1.0;      // 句首/句尾停留，先让人看清开头
const SCROLL_MIN_SPEED: f32 = 22.0; // px/s，约每秒 2 个汉字
const SCROLL_MAX_SPEED: f32 = 90.0;
/// 歌词态左侧固定通道的几何（相对胶囊左沿）。关宠物时不留 48px 贴图位，
/// 封面后缘直接接歌词，避免「关了宠物还空一大段」。纯函数供单测覆盖。
pub(crate) fn lyric_lane_geometry(rings: usize, pet_on: bool) -> (f32, f32) {
    let art_right = if rings > 0 { 36.0 + rings as f32 * 20.0 } else { 32.0 };
    if !pet_on { return (art_right, art_right + LANE_TEXT_GAP); }
    let pet_center = art_right + LANE_PET_HALF + LANE_ART_GAP;
    (pet_center, pet_center + LANE_PET_HALF + LANE_TEXT_GAP)
}

/// 歌词左沿（相对岛体左缘 `left`）：优先让歌词中心对齐岛体中心，
/// 空间不足时夹在左边界 `text_left`（不压封面/宠物）与右边界 `lane_right`（不压播放条）之间。
/// 注意 `center_in_lane` 必须是「岛体中心相对 left 的偏移」（= width/2），
/// 不能传相对 base 原点的 `local_cx`——两套坐标系混用会把歌词整体右移。
pub(crate) fn lyric_centered_left(center_in_lane: f32, text_left: f32, lane_right: f32, text_w: f32) -> f32 {
    let centered = center_in_lane - text_w / 2.0;
    centered.max(text_left).min((lane_right - text_w).max(text_left))
}

pub(crate) const HUD_TRACK_X: f32 = 48.0;
pub(crate) const HUD_TRACK_W: f32 = 150.0;
pub const BAR_W_MIN: f32 = 44.0; // 极简小条
pub const BAR_H_MIN: f32 = 4.5;
pub const FLARE: f32 = 17.6; // 顶部外翻肩宽
pub const FLARE_H: f32 = 16.0; // 外翻收敛高度
pub const RAD: f32 = 33.0; // 底部圆角
pub const WIN_W: f32 = 640.0; // 窗口（透明画布）
pub const CANVAS_W: f32 = WIN_W + 320.0; // 保留右侧通知及阴影的完整空间，原岛仍按 WIN_W 定位。
/// 插件「快捷切换图标」整行预留高度。与页码点共用底栏，展开面板高度会把它算进去。
pub(crate) const PAGE_SHORTCUT_ROW_H: f32 = 24.0;
/// 窗口画布高度必须容得下最高的页面（性能页 360 + 底栏 24），否则插件状态页/性能页会被裁切。
/// 上游 v0.6.70 同款取值；本地旧值 270 会让 canvas 类插件显示不完整。
pub const WIN_H: f32 = 378.0 + PAGE_SHORTCUT_ROW_H;
/// 胶囊皮肤与屏幕顶边的间隙。
pub const PILL_GAP: f32 = 6.0;

/// 胶囊的柔和投影：四周都有，多层叠加近似高斯。
/// 圆角矩形一圈轮廓点（顺时针、首尾闭合），用于沿胶囊外形逐段着色。
fn round_rect_points(r:Rect,radius:f32)->Vec<Pos2>{
    let radius=radius.min(r.width().min(r.height())*0.5).max(0.0);
    let corners=[
        (Pos2::new(r.right()-radius,r.top()+radius),-90.0f32),
        (Pos2::new(r.right()-radius,r.bottom()-radius),0.0),
        (Pos2::new(r.left()+radius,r.bottom()-radius),90.0),
        (Pos2::new(r.left()+radius,r.top()+radius),180.0),
    ];
    let mut points=Vec::with_capacity(4*9+1);
    for (c,a0) in corners {
        for i in 0..=8 {let a=(a0+90.0*i as f32/8.0).to_radians();points.push(c+Vec2::new(a.cos(),a.sin())*radius);}
    }
    points.push(points[0]);
    points
}

fn pill_shadow(painter:&egui::Painter,rect:Rect,radius:f32,strength:f32){
    if strength<=0.01 {return;}
    for (grow,a) in [(10.0f32,0.035f32),(6.5,0.05),(3.5,0.07),(1.5,0.09)] {
        // 每层都是主体的等距外扩（圆角增量 = 横向扩展量）+ 整体下移，
        // 四角圆弧与主体严格同心同形，直线转圆角处不会再叠出错开的半圆凸边。
        let (d,dy)=shape::shadow_expansion(grow);
        let r=Rect::from_min_max(rect.min-Vec2::new(d,d-dy),rect.max+Vec2::new(d,d+dy));
        painter.rect_filled(r,radius+d,Color32::from_black_alpha((255.0*a*strength) as u8));
    }
}
// ---------- 动效参数 ----------
/// 等待超过这个时长才做「轻微胀大」反馈；更短的等待保持静止，
/// 否则弹簧刚鼓一点就被展开打断，反而更突兀。
const SWELL_MIN_MS: u32 = 180;
/// 移开后等待多久开始收起；这段时间内回来不会收。
const LEAVE_DELAY: f64 = 0.12;
/// 切到较矮页面时，旧页边缘保留的续滚带宽度（避免边缘来回移动误收起）。
const PAGE_EDGE_OVERLAP: f32 = 8.0;
const SWELL: (f32, f32) = (1.075, 1.13);
// 展开参数按 `model::OpenAnim` 的配置取，见 `OpenAnim::tuning()`；
// CLOSE 仍用于弹簧初始化与非展开态的回位。
const CLOSE: (f32, f32) = (620.0, 1.0);
const SWELL_K: (f32, f32) = (420.0, 0.8);
const PAGE_SLIDE: f32 = 32.0;
const PAGE_TURN_DURATION: f32 = 0.34;

/// 悬停多久才展开（秒）。`0` 表示当帧就展开；极简模式加倍。防误触另由 `LEAVE_DELAY` 兜底。
fn hover_delay_secs(ms: u32, minimal: bool) -> f64 {
    let ms = if minimal { ms.saturating_mul(2) } else { ms };
    (ms as f64 / 1000.0).min(1.0)
}

// ---------- 收起深度休眠 ----------

/// 收起深度休眠的判定输入（抽成纯值便于单测）。
pub(crate) struct PillStillInput {
    pub liquid:bool, pub open:bool, pub cursor_far:bool, pub transitioning:bool,
    pub ambient:bool, pub lyric_scrolling:bool,
    pub toast:bool, pub media:bool, pub notice:bool,
    /// 注意：这里传的是 `hud_notice.is_none()`（false = 有 HUD 提示在显示）。
    pub hud:bool,
}

/// 收起药丸是否处于「完全静止」：液态玻璃 + 已收起 + 鼠标远离 + 无任何动画/
/// 媒体/通知。静止持续满 2 分钟才进 1Hz 深休眠（见 frame 的档位计算）。
/// 宠物不进门槛：深休眠期间宠物动画整体冻结（见 deep_sleep 字段），
/// 比让「系统级不空闲就永远醒着的宠物」挡住休眠更合理。
pub(crate) fn pill_still(i:PillStillInput)->bool {
    i.liquid && !i.open && i.cursor_far && !i.transitioning && !i.ambient
        && !i.lyric_scrolling && !i.toast && !i.media && !i.notice && i.hud
}

#[cfg(test)]
mod pill_still_tests {
    use super::{pill_still,PillStillInput};
    fn input() -> PillStillInput {
        PillStillInput{liquid:true,open:false,cursor_far:true,transitioning:false,
            ambient:false,lyric_scrolling:false,
            toast:false,media:false,notice:false,hud:true}
    }
    #[test]
    fn collapsed_idle_without_media_enters_deep_sleep(){assert!(pill_still(input()));}
    #[test]
    fn open_or_cursor_near_blocks_deep_sleep(){
        let mut i=input(); i.open=true; assert!(!pill_still(i));
        let mut i=input(); i.cursor_far=false; assert!(!pill_still(i));
    }
    #[test]
    fn media_or_lyrics_or_notice_blocks_deep_sleep(){
        let mut i=input(); i.media=true; assert!(!pill_still(i),"音乐在播时按设计不休眠");
        let mut i=input(); i.lyric_scrolling=true; assert!(!pill_still(i));
        let mut i=input(); i.notice=true; assert!(!pill_still(i));
        let mut i=input(); i.toast=true; assert!(!pill_still(i));
        let mut i=input(); i.ambient=true; assert!(!pill_still(i));
        let mut i=input(); i.transitioning=true; assert!(!pill_still(i));
        let mut i=input(); i.hud=false; assert!(!pill_still(i));
        // 宠物不进门槛：深休眠时宠物动画整体冻结。
    }
    #[test]
    fn non_liquid_skin_never_sleeps(){
        let mut i=input(); i.liquid=false; assert!(!pill_still(i));
    }
}

#[cfg(test)]
mod status_layout_tests {
    use super::App;
    use crate::island_status::Status;
    use eframe::egui::Color32;
    fn status(id:&str,text:&str,priority:i32,progress:Option<f64>)->Status {
        Status{id:id.into(),text:text.into(),detail:String::new(),seconds:0.0,progress,
            color:"blue".into(),click:String::new(),priority,ttl:0.0,icon:String::new(),app:String::new(),
            badge:None,banner_only:false,paused:false}
    }
    #[test]
    fn maa_inserts_after_equal_and_before_lower_priority(){
        let live=[status("high","高",5,None),status("low","低",0,None)];
        let maa=status("maa","MAA",5,Some(0.5));
        let merged=App::merge_statuses(&live,Some(&maa));
        let ids:Vec<_>=merged.iter().map(|s|s.id.as_str()).collect();
        assert_eq!(ids,vec!["high","maa","low"]);
    }
    #[test]
    fn progress_status_uses_narrow_ring_width(){
        assert_eq!(App::status_item_width(&status("x","长标题长标题",0,Some(0.5))),App::STATUS_RING_W);
        let text=App::status_item_width(&status("x","短",0,None));
        assert!(text>App::STATUS_RING_W && text<=160.0);
    }

    #[test]
    fn capsule_tints_cycle_red_green_blue(){
        let tints:Vec<_>=(0..4).map(App::status_chip_tint).collect();
        assert_eq!(tints[0],Color32::from_rgba_unmultiplied(242,96,96,56));
        assert_eq!(tints[1],Color32::from_rgba_unmultiplied(96,224,136,56));
        assert_eq!(tints[2],Color32::from_rgba_unmultiplied(96,178,250,56));
        assert_eq!(tints[3],tints[0]);
    }

    #[test]
    fn width_budget_decides_shape(){
        let list=[status("dl","很长的文件名",3,Some(0.5)), status("agent-x","运行中",1,None)];
        // 预算充足：都走胶囊，有进度的也是胶囊（进度画底部条）。
        let (w,rings)=App::status_render_modes(&list,1000.0);
        assert_eq!(rings,vec![false,false]);
        assert!(w[0]>App::STATUS_RING_W);
        // 预算只够一条：低优先级（agent-x）降级为圆环，高优先级保持胶囊。
        let (w,rings)=App::status_render_modes(&list,100.0);
        assert_eq!(rings,vec![false,true]);
        assert_eq!(w[1],App::STATUS_RING_W);
        assert!(w[0]>App::STATUS_RING_W);
    }

    #[test]
    fn maa_uses_capsule_when_room_and_ring_when_tight(){
        let list=[status("maa","长任务名",5,None)];
        // MAA 不再有 id 特例：宽预算走胶囊，窄预算才降级圆环。
        let (w,rings)=App::status_render_modes(&list,1000.0);
        assert_eq!(rings,vec![false]);
        assert!(w[0]>App::STATUS_RING_W);
        let (w,rings)=App::status_render_modes(&list,40.0);
        assert_eq!(rings,vec![true]);
        assert_eq!(w[0],App::STATUS_RING_W);
    }
}

// ---------- 控件玻璃 ----------
/// 岛内会上 GPU 玻璃的小控件。**顺序就是 uniform 槽位顺序**。

/// 专注页「专注 / 休息」分段按钮的几何（面板局部坐标），和 pages.rs page_focus 一致。
/// 返回 (矩形, 圆角)。
fn focus_tab_geom(focus:bool)->(Rect,f32){
    let x=if focus {148.0}else{292.0};
    (Rect::from_min_size(Pos2::new(x,94.0),Vec2::new(88.0,25.0)),12.5)
}

/// 控件弹簧的档位（手感调参表）：
/// 按压 300·1.0（临界阻尼，松手不过冲）/ 指示器位置 300·0.5（会冲过头再晃回来）/
/// 值类 1000·1.0（临界阻尼）。
///
/// 按压为什么是临界阻尼：Apple 把动效按「效果」与「空间」分档，颜色/亮度/按压缩放
/// 属于效果型，标准阻尼比是 1.0（不回弹），约 0.8 才允许一点点回弹；M3 Expressive
/// 同理——effect token 用 dampingRatio=1.0，只有 spatial token 才允许 overshoot。
/// 用户可调的阻尼比只作用于入场（空间型），按压固定不吃它。
const CTL_PRESS: (f32, f32) = (300.0, 1.0);
const CTL_APPEAR: (f32, f32) = (320.0, 0.55);
/// 按压时圆片胀到多大：Apple/M3 的按压缩放标准是 3~4%（0.96~0.97），
/// 且是 paint-time 缩放、不动布局；这里取 4%（上限 5.5%），已超过 2% 文字死区，
/// 按压缩放不会再触发文字重采样。
const CTL_PRESS_SCALE: f32 = 0.04;

pub struct Options {
    /// 是否联网查歌词（录制/测试时关掉）。
    pub fetch_lyrics: bool,
    /// 吉祥物在多久无操作后出现（秒）。
    pub pet_idle: f64,
    /// 启动期的独显偏好快照：设置页据此提示需重启，避免用全局环境变量。
    pub liquid_prefer_dgpu_boot: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self { fetch_lyrics: true, pet_idle: 45.0, liquid_prefer_dgpu_boot: true }
    }
}


pub use crate::messenger::{Messenger,Unread};

/// 展开后未读胶囊的宽度、离面板的间距和每个图标占的高度。
pub(crate) const UNREAD_W: f32 = 40.0;
pub(crate) const UNREAD_GAP: f32 = 8.0;
pub(crate) const UNREAD_SLOT: f32 = 36.0;
/// 收起时两个来源图标的间距：并排各占一格，不叠放。
fn unread_step(_horizontal: bool) -> f32 { 22.0 }





#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Phase {
    Focus,
    Rest,
}

impl Phase {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Phase::Focus => crate::t!("app.focus_time"),
            Phase::Rest => crate::t!("app.break"),
        }
    }
}

pub(crate) struct Pomo {
    pub phase: Phase,
    pub remaining: f32,
    pub running: bool,
    /// 专注/休息完成的提醒尚未确认：收起态以红点徽标持续显示，直到用户确认。
    pub(crate) completion_pending: bool,
}

/// 本地歌词（酷狗、汽水）每 5 秒复查，最多约 1 分钟；网络失败每 30 秒重试，最多约 5 分钟。手动点重试会重新计数。
const NATIVE_RETRIES:u32=12;
const NETWORK_RETRIES:u32=10;

/// 与 `format!("{title}|{artist}|{duration:.0}")` 等价，但不分配内存：界面每帧要比较好几次。
/// 长歌词横向滚动的参数：溢出宽度与速度（都是点/秒口径的点）。
#[derive(Clone,Copy,Debug)]
struct LyricScroll {overflow:f32,speed:f32}

/// 歌词排版缓存。
/// 没有它时 `update_island_lyric_layout` 每帧都要从 11pt 逐级试到 8pt，
/// 一句中文最多重排 7 次；缓存后同一句只排一次。
struct LyricLayoutCache {
    text:String,
    width:f32,
    white:bool,
    title:bool,
    galley:std::sync::Arc<egui::Galley>,
    /// 8pt 仍放不下时的溢出宽度（点），>0 表示要横向滚动。
    overflow:f32,
}

impl LyricLayoutCache {
    fn matches(&self,text:&str,width:f32,white:bool,title:bool)->bool {
        self.text==text && (self.width-width).abs()<0.5 && self.white==white && self.title==title
    }
}

/// 滚动速度：让整句尽量在本句时长内滚完，同时夹在可读区间。
/// egui 0.35 移除了 raw_scroll_delta，只保留逐帧平滑的 smooth_scroll_delta。
/// 岛仔的翻页/列表滚动是自定义交互，需要 0.31 的「本帧滚轮原始增量」语义：
/// 从本帧事件里按 unit 换算后直接求和（等价旧 raw_scroll_delta.y）。
pub(crate) fn raw_scroll_y(ctx: &egui::Context) -> f32 {
    ctx.input(|i| {
        i.events.iter().filter_map(|e| match e {
            egui::Event::MouseWheel { unit, delta, modifiers, .. } => {
                let mut d = match unit {
                    egui::MouseWheelUnit::Point => *delta,
                    egui::MouseWheelUnit::Line => 8.0 * *delta,
                    egui::MouseWheelUnit::Page => i.viewport_rect().height() * *delta,
                };
                if modifiers.shift { d = egui::vec2(d.x + d.y, 0.0); }
                Some(d.y)
            }
            _ => None,
        }).sum()
    })
}

fn lyric_scroll_speed(overflow:f32,window:f32)->f32 {
    let travel=(window-2.0*SCROLL_DWELL).max(0.8);
    (overflow/travel).clamp(SCROLL_MIN_SPEED,SCROLL_MAX_SPEED)
}

/// 滚动位移：句首停留 `SCROLL_DWELL` 秒后匀速推进，到尾部停住。
fn lyric_scroll_offset(elapsed:f32,speed:f32,overflow:f32)->f32 {
    ((elapsed-SCROLL_DWELL).max(0.0)*speed).min(overflow)
}

fn lyric_key_matches(key:&str,media:&NowPlaying)->bool {
    use std::io::Write;
    let Some(rest)=key.strip_prefix(media.title.as_str()).and_then(|rest|rest.strip_prefix('|')) else{return false;};
    let Some(rest)=rest.strip_prefix(media.artist.as_str()).and_then(|rest|rest.strip_prefix('|')) else{return false;};
    let mut buffer=[0u8;32];
    let mut cursor=std::io::Cursor::new(&mut buffer[..]);
    if write!(cursor,"{:.0}",media.duration).is_err(){return rest==format!("{:.0}",media.duration);}
    let written=cursor.position() as usize;
    rest.as_bytes()==&buffer[..written]
}

#[test]
fn lyric_key_matches_the_formatted_key_without_allocating(){
    for (title,artist,duration) in [("歌","手",120.4),("A|B","C",0.0),("歌","",239.5),("歌","手",240.5),("","",f64::NAN),("t","a",1e30)] {
        let media=NowPlaying{title:title.into(),artist:artist.into(),duration,..Default::default()};
        let key=format!("{}|{}|{:.0}",title,artist,duration);
        assert!(lyric_key_matches(&key,&media),"{key}");
        assert!(!lyric_key_matches(&format!("{key}0"),&media));
        assert!(!lyric_key_matches(&format!("x{key}"),&media));
    }
}

/// 发起歌词查询时的歌曲信息，类型已搬到 `state/lyrics.rs`。
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
enum SongChange {
    /// 换了一首歌：立即清空旧歌词并重新查询。
    Different,
    /// 同一首，只是时长、写法等补全：已有同步歌词时不再查询。
    Same,
    /// 同一首，署名有补全：重新查询，但查询期间继续显示已有歌词。
    Refined,
}

fn song_change(previous:&LyricSong,media:&NowPlaying)->SongChange {
    if !previous.source.eq_ignore_ascii_case(&media.source) {return SongChange::Different;}
    match (previous.song_id,media.song_id) {
        (Some(old),Some(new))=>return if old==new {SongChange::Same}else{SongChange::Different},
        _=>{}
    }
    // 同名的不同版本（现场版、伴奏等）时长通常不同：两边都已知且相差超过 3 秒视为不同歌曲。
    if previous.duration>0.0 && media.duration>0.0 && (previous.duration-media.duration).abs()>3.0 {return SongChange::Different;}
    match lyrics::song_relation(&previous.title,&previous.artist,&media.title,&media.artist) {
        Some(true)=>SongChange::Same,
        Some(false)=>SongChange::Refined,
        None=>SongChange::Different,
    }
}


/// v0.5.5：邮件面板与设置表单的界面状态。正文只在内存里过一次，不落盘。
#[derive(Default)]
pub(crate) struct MailState {
    pub privacy:crate::mail_privacy::Privacy,
    pub manage:crate::mail_manage_ui::State,
    pub accounts: Vec<mail::Account>,
    /// 每个账号的连接状态，键是邮箱小写。
    pub status: HashMap<String, mail::Status>,
    /// 最近邮件，新的在前，最多 60 封。
    pub recent: Vec<mail::Item>,
    /// 等当前帧确认避让状态后再决定通知样式。
    code_alerts: Vec<(String,u32,String)>,
    /// 设置页里「测试连接」的结果。
    pub note: String,
    pub testing: Option<String>,
    pub form: MailForm,
    /// 面板里点开的邮件（账号 + uid，避免两个账号 uid 撞车）。
    pub open_uid: Option<(String, u32)>,
    pub reading: Option<mail::Item>,
    pub reader_focus: bool,
    /// 已经提醒过的会议，键是 `UID + DTSTART`（邮件和日历两条来源共用）。
    pub fired: std::collections::HashSet<String>,
    /// 邮件新到时铃铛动画起点（上游 v0.6.66：仅验证码提醒也能在岛上有反馈）。
    pub bell_at: Option<f64>,
}

#[derive(Default)]
pub(crate) struct MailForm {
    pub provider: mail::Provider,
    pub custom: mail::CustomImap,
    pub email: String,
    pub password: String,
    pub show: bool,
    /// Gmail 手动代理开关（上游 v0.6.70）。
    pub use_windows_proxy: bool,
    /// 设置页的「添加邮箱」弹窗是否打开。
    pub open: bool,
}

impl MailState {
    /// 最近一封带验证码的邮件。
    pub fn code_item(&self) -> Option<&mail::Item> {self.recent.iter().find(|m|m.code.is_some())}
    pub(crate) fn alert_code_item(&self, account: &str, uid: u32, now: f64, hide_seconds: u32) -> Option<&mail::Item> {
        self.recent.iter().find(|item| {
            item.uid == uid && item.account.eq_ignore_ascii_case(account) && item.code.is_some()
                && !self.privacy.hidden(item, now, hide_seconds)
        })
    }
    pub fn status_of(&self, email: &str) -> mail::Status {
        self.status
            .get(&email.to_ascii_lowercase())
            .cloned()
            .unwrap_or(mail::Status::Idle)
    }
}

/// 日程（CalDAV）的待办界面状态。密码只在表单里暂存，保存后立刻清掉。
#[derive(Default)]
pub struct TaskCalendarState {
    /// 专用待办账号；None 时复用已连接的日程账号。
    pub account: Option<crate::calendar::Config>,
    pub(crate) form: CalendarForm,
    pub note: String,
    pub note_error: bool,
    test_id: u64,
    pending_password: Option<String>,
    feeds: Vec<TaskCalendarFeed>,
}

pub(crate) struct TaskCalendarFeed {
    config: crate::calendar::Config,
    dedicated: bool,
    pub batch: Option<crate::calendar::tasks::TaskBatch>,
    pub error: String,
}

impl TaskCalendarState {
    fn load() -> Self {
        Self { account: crate::calendar::load_task_config(), ..Self::default() }
    }

    pub(crate) fn feed(&self, config: &crate::calendar::Config) -> Option<&TaskCalendarFeed> {
        let dedicated = self.account.is_some();
        self.feeds.iter().find(|feed| feed.config == *config && feed.dedicated == dedicated)
    }

    fn accept(&mut self, config: crate::calendar::Config, dedicated: bool, result: Result<crate::calendar::tasks::TaskBatch, String>) {
        // 同一平台只保留当前连接，等待其他账号的结果时仍可浏览其上次数据。
        self.feeds.retain(|feed| feed.config.provider != config.provider || (feed.config == config && feed.dedicated == dedicated));
        let index = self.feeds.iter().position(|feed| feed.config == config).unwrap_or_else(|| {
            self.feeds.push(TaskCalendarFeed { config, dedicated, batch: None, error: String::new() });
            self.feeds.len() - 1
        });
        let feed = &mut self.feeds[index];
        match result {
            Ok(batch) => {
                feed.error.clear();
                if let Some(previous) = feed.batch.as_mut().filter(|previous| batch.partial && !previous.partial) {
                    previous.warning = batch.warning;
                } else {
                    feed.batch = Some(batch);
                }
            }
            Err(error) => feed.error = error,
        }
    }
}

#[derive(Default)]
pub(crate) struct CalendarState {
    pub local: Vec<crate::local_calendar::Entry>,
    pub local_error: String,
    pub draft: Option<crate::local_calendar::Draft>,
    pub feeds: Vec<CalendarFeed>,
    pub config: Option<calendar::Config>,
    /// 未来 24 小时的日程（提醒也读这里）。
    pub events: Vec<mail::Meeting>,
    pub view: crate::calendar_ui::State,
    /// 上游按日期浏览模式与起始项。
    pub agenda: bool,
    pub agenda_first: usize,
    pub connected: bool,
    pub last_sync: String,
    /// 连续失败次数；>= 2 才在设置页显示红字。
    pub failures: u32,
    pub error: String,
    pub testing: bool,
    /// 设置表单里的提示（成功/失败/粘贴拆分的说明）。
    pub note: String,
    /// `note` 是不是错误提示（界面显示成红字）。
    pub note_error: bool,
    pub form: CalendarForm,
    /// 「测试并保存」用的临时密码，测试成功才落盘。
    pub test_password: String,
    /// 导入 .ics 文件的结果说明。
    pub import_note: String,
    pub warning:String,
}

pub(crate) struct CalendarFeed {
    pub config: calendar::Config,
    pub events: Vec<mail::Meeting>,
    pub month: crate::calendar_ui::State,
    pub connected: bool,
    pub last_sync: String,
    pub failures: u32,
    pub error: String,
    pub warning:String,
}

impl CalendarFeed {
    fn new(config: calendar::Config) -> Self {
        Self { config, events: vec![], month: Default::default(), connected: false,
            last_sync: String::new(), failures: 0, error: String::new(), warning:String::new() }
    }
}

#[derive(Default)]
pub(crate) struct CalendarForm {
    pub provider: calendar::Provider,
    /// 自定义 CalDAV 的服务器地址。
    pub server: String,
    pub username: String,
    pub password: String,
    pub show: bool,
    pub guide_open: bool,
    /// 设置页的「添加日历」弹窗是否打开。
    pub open: bool,
    /// 当前弹窗发起的保存成功后才自动关闭；手动关闭/重新打开会撤销。
    pub close_after_save: bool,
}

impl CalendarForm {
    pub(crate) fn show_add_dialog(&mut self) {
        // 重复打开同一个仍在显示的弹窗时，不丢失它自己的保存请求。
        if !self.open { self.close_after_save = false; }
        self.open = true;
        self.guide_open = true;
    }

    pub(crate) fn dismiss_add_dialog(&mut self) {
        self.open = false;
        self.close_after_save = false;
    }
}

impl CalendarState {
    pub fn load() -> Self {
        let config = calendar::load_config();
        let form = CalendarForm { provider: calendar::selected_provider(),
            username: config.as_ref().map(|cfg| cfg.username.clone()).unwrap_or_default(),
            server: config.as_ref().filter(|cfg| cfg.provider.custom_server()).and_then(|cfg| cfg.server.clone()).unwrap_or_default(), ..Default::default() };
        let feeds = calendar::load_configs().into_iter().map(CalendarFeed::new).collect();
        let (local,local_error)=match crate::local_calendar::load(){Ok(events)=>(events,String::new()),Err(error)=>(vec![],error)};
        Self { config, form, feeds, local, local_error, ..Default::default() }
    }

}

#[derive(Clone)]
struct PositionDrag {
    start: Vec2,
    /// 本段拖动的起始偏移（未取整，换边后重置），单位与 `island_offset` 相同。
    offset: f32,
    original: (model::Dock, i32),
    /// 跨屏拖动：起始时的屏幕选择（display_id 为空表示跟随主屏）与当时所在屏的物理 id。
    original_display: String,
    original_monitor: Option<String>,
}

// ---------- 拖动位置动效 ----------
/// 原地按住这么久即「拿起」岛体，不必先移动鼠标。
const LIFT_HOLD: f64 = 0.12;
/// 拿起 / 放下：略欠阻尼，提起时轻轻弹一下，放下时回落。
const LIFT_K: (f32, f32) = (420.0, 0.38);
/// 拿起后放大：沿停靠边方向 / 离开停靠边方向。
const LIFT_SCALE: (f32, f32) = (0.08, 0.14);
/// 窗口跟手：明显拖尾并略微冲过光标；松手后落位回弹一两下。
const GLIDE_FOLLOW: (f32, f32) = (320.0, 0.72);
const GLIDE_SETTLE: (f32, f32) = (380.0, 0.38);
/// 移动越快沿运动方向拉得越长（最多 22%），厚度方向相应收窄。
const STRETCH_MAX: f32 = 0.22;
const STRETCH_SPEED: f32 = 1400.0;
/// 吸附范围（`island_offset` 单位）：居中和拖动前的位置。
const DRAG_MAGNET: f32 = 5.0;
/// 吸住居中后要拖出更远才松开，停在中间时稳稳「咬住」，不会被手抖带走。
const CENTER_RELEASE: f32 = 9.0;
/// 离居中多近开始浮现轮廓描边（`island_offset` 单位）。
const CENTER_GUIDE_RANGE: f32 = 24.0;
/// 吸附瞬间沿轮廓从中心向两端扫开的光，持续时长（秒）。
const CENTER_SWEEP: f64 = 0.55;
/// 已居中的提示色（绿）：岛体描边、外发光和扫光统一用它，颜色本身就是「对准了」。
const CENTER_TINT: (f32, f32, f32) = (88.0, 222.0, 140.0);

#[cfg(feature="sdk-js")]
#[derive(Default)]
pub(crate) struct PinnedFrame {
    repaint_after: Option<Duration>,
    animating: bool,
}

#[cfg(feature="sdk-js")]
impl PinnedFrame {
    pub(crate) fn include(&mut self, repaint_after: Option<Duration>, animating: bool) {
        let repaint_after = if animating {
            repaint_after.map(|delay| delay.max(Duration::from_nanos(33_333_334)))
        } else {
            repaint_after
        };
        self.repaint_after = self.repaint_after.into_iter().chain(repaint_after).min();
        self.animating |= animating;
    }
}

pub struct App {
    #[cfg(windows)]
    pub(crate) wireless_enhancement: crate::bt::halo_component::Component,
    #[cfg(feature="sdk-js")]
    plugin_keyboard: Option<crate::sdk_spike::local::plugin_keyboard::Session>,
    #[cfg(feature="sdk-js")]
    pub(crate) visible_plugin_pins: Vec<usize>,
    #[cfg(feature="sdk-js")]
    pub(crate) pinned_entry_rects: Vec<(model::Dock, Rect)>,
    #[cfg(feature="sdk-js")]
    pinned_return_page: Option<usize>,
    #[cfg(feature="sdk-js")]
    pub(crate) pinned_frame: PinnedFrame,
    #[cfg(feature="sdk-js")]
    pinned_was_animating: bool,
    pub opts: Options,
    pub settings: model::Settings,
    pub(crate) todos: model::TodoList,
    pub(crate) water: model::Water,
    pub(crate) shelf: model::Shelf,

    // 形变
    pub(crate) w: Spring,
    pub(crate) h: Spring,
    pub(crate) open: bool,
    hover_since: Option<f64>,
    leave_since: Option<f64>,
    /// 本次展开前的悬停范围，以画布中心为原点。
    hover_open_area: Option<Rect>,
    /// 前台切换导致的强制收起：光标离开前不再自动展开。
    pub hover_lock: bool,
    pub(crate) reveal: f32,
    position_drag: Option<PositionDrag>,
    /// 拖动中和松手落位期间的窗口位置（未取整），落定后回到 `settings.island_offset`。
    drag_glide: Option<anim::Spring>,
    /// 拿起程度 0..1（可略过冲）与速度拉伸量，只影响岛体外形，不影响展开进度。
    drag_lift: anim::Spring,
    drag_stretch: anim::Spring,
    /// 拖动时是否吸在居中；进入吸附的时刻用于触发扫光和「咔嗒」。
    pub(crate) center_locked: bool,
    center_lock_at: f64,
    /// 居中描边可见度 0..1（越靠近居中越清晰）与「已居中」点亮程度 0..1。
    pub(crate) center_guide: f32,
    pub(crate) center_lock_a: f32,
    /// 跨屏拖动：屏幕接缝提示强度与刚换屏的时刻（用于抵达侧向扫光）。
    pub(crate) seam_guide: f32,
    crossed_at: f64,
    /// 光标停在日期时间拖动区的起始时间：停留越久把手提示越明显，划过不打扰。
    grip_hover_since: Option<f64>,

    // 切页
    pub(crate) page: usize,
    page_from: usize,
    page_from_offset: f32,
    page_from_opacity: f32,
    page_from_title_opacity: f32,
    #[cfg(feature="sdk-js")]
    status_pages: Vec<(String, String)>,
    #[cfg(feature="sdk-js")]
    plugin_canvas_frame: Option<(usize, crate::plugin_status_ui::InteractionResponse)>,
    #[cfg(feature="sdk-js")]
    plugin_form_focused: bool,
    #[cfg(feature="sdk-js")]
    pub(crate) pinned_displays: Vec<crate::local_plugins_root::local::PinnedDisplay>,
    #[cfg(feature="sdk-js")]
    pinned_horizontal_width: f32,
    page_scroll_area: Option<Rect>,
    page_to_offset: f32,
    page_t0: f64,
    /// 邮件页「全部/未读」指示器的滑动弹簧（0=全部，1=未读；Pack-v2 demo 300/0.5）。
    mail_tab: Spring,
    /// 正在渲染翻页过渡里快速淡出的旧页（见 body 的 in_tx 分支）。
    /// 旧页控件一律走矢量玻璃：GPU 透镜没有透明度通道，跟不了 old_a 淡出。
    old_page_render: bool,
    /// 上一帧是否展开，只在「收起 → 展开」沿请求一次立即采样。
    /// 自动主题不再锁快照：GPU 透镜提前放行后，矢量预览与 GPU 读同一个 liquid_k。
    was_open: bool,
    dots: [Spring; 12],
    #[cfg(feature="sdk-js")]
    status_dots: Vec<Spring>,
    wheel: WheelAccumulator,
    wheel_page_at: f64,

    // 拖入
    #[cfg(all(windows, feature="sdk-js"))]
    plugin_file_drop: crate::sdk_spike::local::plugin_file_drop::State,
    #[cfg(all(windows, feature="sdk-js"))]
    codex_live: crate::sdk_spike::codex_live::Client,
    #[cfg(all(windows, feature="sdk-js"))]
    codex_panel: crate::codex_live_ui::Panel,
    pub(crate) drag_hot: bool,
    pub(crate) drag_departing: bool,
    pub(crate) drag_a: f32,
    drag_saved: Option<usize>,

    // 置物架
    pub(crate) shelf_scroll: Spring,
    pub(crate) shelf_first: usize,
    pub(crate) shelf_menu_rect: Option<Rect>,
    pub(crate) shelf_x: HashMap<PathBuf, Spring>,
    pub(crate) shelf_born: HashMap<PathBuf, f64>,
    pub(crate) icons: crate::icons::Cache,
    pub(crate) avoidance: crate::avoidance::Picker,
    pub(crate) confirm_clear: Option<f64>,
    /// 置物架页的两个分栏：0 = 文件，1 = 剪贴板。
    pub(crate) shelf_tab: usize,
    pub clipboard: crate::clipboard::Shared,
    pub(crate) clip_first: usize,
    pub(crate) clip_confirm_clear: Option<f64>,
    /// 剪贴板搜索词；非空时列表只显示命中的记录。
    pub(crate) clip_query: String,
    pub(crate) clip_search_focus: bool,
    /// 搜索输入框是否展开（面板表头平时只放一个「搜索」按钮）。
    pub(crate) clip_search_open: bool,
    /// 搜索框这一帧是否真的有键盘焦点（只有这时才处理 ↑↓ / Enter）。
    pub(crate) clip_typing: bool,
    /// 键盘选中的行（过滤后列表的下标）。
    pub(crate) clip_sel: usize,

    // ---- 液态玻璃「水滴搜索框」交互状态（ MetaballSearchRunner 移植）----
    // 状态：0=IDLE 1=DRAG 2=CAPSULE 3=RETRACT。
    pub(crate) liquid_search_state: u8,
    /// 拖拽指针在面板局部坐标的位置（cx/cy 弹簧的目标）。
    pub(crate) liquid_search_ptr: Pos2,
    /// 松手瞬间的指针 y（用于过冲手感判定，记录速度用）。
    pub(crate) liquid_search_last_ptr: Pos2,
    // 七个几何/材质弹簧：cx,cy=水滴中心；bx,by=半宽半高（圆角=min）；k=融合；cont=压暗。
    pub(crate) ls_cx: Spring,
    pub(crate) ls_cy: Spring,
    pub(crate) ls_bx: Spring,
    pub(crate) ls_by: Spring,
    pub(crate) ls_k: Spring,
    pub(crate) ls_cont: Spring,

    // 饮水
    pub(crate) water_ring: Spring,
    pub(crate) water_ml: f32,
    pub(crate) water_view: usize,
    pub(crate) water_view_t: Spring,
    pub(crate) sit_view_t: Spring,
    /// 饮水页当前是否显示「站立提醒」。
    pub(crate) sit_mode: bool,
    /// 健康提醒设置里是否打开了「提醒时段」二级页（时段 + 午休）。
    pub(crate) health_time: bool,
    pub(crate) remind_t: Spring,
    pub(crate) last_reminder: f64,
    pub(crate) health_pending: [bool;2],
    pub(crate) fullscreen_hidden: bool,
    /// 热键展开后等鼠标进入；期间不因悬停离开而收起。
    pub(crate) hotkey_waiting_for_mouse: bool,
    /// 久坐计时起点，确认提醒或点「起身了」后重置。
    pub(crate) sit_start: f64,
    pub(crate) sit_t: Spring,

    // 时光岛
    pub(crate) time_island: crate::time_island::State,

    // 专注
    pub(crate) pomo: Pomo,
    pub(crate) settings_editing: bool,
    pub(crate) ring_shown: Spring,
    pub(crate) reset_spin: Spring,

    // 待办
    pub(crate) adding: bool,
    pub(crate) editing: Option<usize>,
    pub(crate) buf: String,
    pub(crate) todo_input_focused: bool,
    /// 待办页本帧内联输入框的矩形（由 page_todo 按行位置写入，帧末 input_field 读取）。
    pub(crate) todo_input_rect: Option<Rect>,
    todo_ime_active: bool,
    todo_ime_frame: bool,
    pub(crate) todo_pop: Spring,

    // 音乐
    pub(crate) ly: LyricsState,
    pub(crate) ly_worker: Option<std::thread::JoinHandle<()>>,
    pub(crate) show_lyrics: bool,
    island_lyric_layout: Option<std::sync::Arc<egui::Galley>>,
    /// 组合样式排版后的「字形序号 → 源字节偏移 + 是否 RTL」映射；空表示当前句没走样式。
    #[cfg(feature="sdk-js")]
    island_lyric_style_map: Vec<(usize,bool)>,
    island_lyric_cache: Option<LyricLayoutCache>,
    /// 长歌词滚动参数；Some 表示当前句放不下、正在横向滚动。
    island_lyric_scroll: Option<LyricScroll>,
    /// 滚动时间基准：(歌词行号, 文本)。变化即重置起点（副歌重复同一句也要重置）。
    island_lyric_scroll_key: (Option<usize>,String),
    island_lyric_scroll_start: f64,
    media_anchor: (String, f64, f64, bool),
    pub(crate) player:crate::state::MediaState,
    /// 封面纹理 + 加载时预计算好的流体取色。CPU 侧 ColorImage 不在这里保留：
    /// egui TextureHandle 自己带 resolution，取色只在换封面时算一次。
    pub(crate) music_artwork: Option<(egui::TextureHandle,[f32;3],usize)>,

    forced_open_until:f64,
    /// 鼠标穿透开关：开启后按住 `settings.mouse_passthrough_key` 临时让主岛
    /// 点击穿透到下层窗口，松开恢复；普通悬停展开与自动避让不受影响。
    pub(crate) mouse_passthrough_enabled: bool,
    #[cfg(windows)]
    pub island_hotkey_error: bool,
    /// 控件弹簧：入场（跟着 `reveal` 张开，带过冲）与按压（果冻回弹）。
    /// 公式 a = -k(x-target) - 2ζ√k·v，和岛体自己的 w/h 同一套实现。
    pub(crate) ctl_appear:[anim::Spring; CTL_N],
    pub(crate) ctl_press:[anim::Spring; CTL_N],
    /// 控件悬停 0..1 弹簧：供材质 Frame.ctl_shape.z（悬停）使用，与按压弹簧同节奏。
    pub(crate) ctl_hover:[anim::Spring; CTL_N],
    /// 进度条圆钮拖动中的实时目标位置（秒）。pages.rs 拖动中每帧写入、松手清空。
    /// GPU 圆钮的几何（`seek_geom`）必须用它 —— `music_seek_ui` 只在松手时写入，
    /// 拖动中圆钮会停在播放器旧位置，表现为「进度条动了圆钮延迟才到」。
    pub(crate) music_seek_drag:Option<f64>,
    /// 圆钮拖动放大弹簧（ LiquidGlass-Pack-v2：拖动时尺寸 ×(1+0.9·sp)、
    /// mag 1→1.9；press 档 k=1000 ζ=1 临界阻尼，干脆不过冲）。
    seek_drag:anim::Spring,
    /// 本帧哪些控件真的交给了 GPU（pages.rs / 共用 chrome 据此跳过矢量玻璃片）。
    ctl_gpu:[bool; CTL_N],
    /// 主键是否按着（控件弹簧在页面绘制之前就要知道，读不到 egui 的 response）。
    ctl_down:bool,
    pub settings_open:bool,
    settings_window:std::sync::Arc<std::sync::Mutex<crate::settings_window::State>>,
    pub displays:Vec<crate::display_layout::Display>,
    browser_at_top:bool,
    browser_minimal_active:bool,
    /// 毛玻璃着色量（平滑过渡，避免背景变化时闪烁）；0 表示尚未初始化。
    glass_tint:f32,
    pub(crate) fluid:crate::fluid::Fluid,
    pub(crate) fluid_origin:Pos2,
    fluid_art:Option<egui::TextureId>,
    fluid_title:String,
    /// 悬浮云每帧刷新的颜色纹理：低分辨率交给 GPU 双线性插值，避免每帧生成上万顶点。
    fluid_tex:Option<egui::TextureHandle>,
    /// Fluid 胶囊纹理的状态快照：状态未变时跳过每帧 12800 次 compose 与纹理上传。
    fluid_tex_state:Option<(f32,f32,f32,[f32;3],(f32,f32),f32,(f32,f32),f32)>,
    /// 液态玻璃材质系数：1 = 浅色材质（深墨字），0 = 深色材质（白字），按背景亮度平滑过渡。
    liquid_k:f32,
    /// 液态玻璃的重绘档位：0=不管（交给原有节拍）、1=60fps（有动画/悬停/拖动）、
    /// 2=30fps（有环境动画）、3=静止档（帧率=设置项 liquid_idle_fps，默认 15fps）；
    /// 收起深度休眠（1Hz）在 2/3 档上叠加，由 liquid_deep_sleep 开关控制。
    /// 由 `frame()` 每帧写入，`out.repaint_after` 消费。
    glass_tick:u8,
    /// 收起且完全静止的起始时刻：持续 2 分钟进入深度休眠（整条管线降到 1Hz）。
    pill_still_since:Option<f64>,
    /// 当前是否处于收起深度休眠（1Hz）；宠物动画此时整体冻结。
    deep_sleep:bool,
    /// 深休眠工作集裁剪的下次允许时刻：进入即裁，之后每 5 分钟补一次。
    workset_trim_at:f64,
    /// 收起且安静（允许音乐在播）的起始时刻：满 `WORKSET_IDLE` 秒就回收一次工作集。
    /// 和 `pill_still_since` 分开：那个是「降到 1Hz、冻宠物」的深休眠门槛（2 分钟），
    /// 用户能感知；工作集回收只是把驻留页还给系统，早做才不至于收起后数字挂着一分钟不动。
    workset_quiet_since:Option<f64>,
    /// 宠物动画时钟：非休眠时跟随 self.t，深休眠时冻结在入睡前姿势。
    pet_anim_t:f64,
    /// 形变强度 0..1：由展开进度的**变化速度**驱动，带衰减。
    /// 用来让玻璃光学在展开/折叠时参与过渡。不能直接用 progress ——
    /// 实测面板高度 100ms 内就从 45 跳到 210，progress 几乎立刻到 1，
    /// 基于 progress 包络的增强根本来不及出现。
    glass_morph:f32,
    last_progress:f32,
    window_origin:[f32;2],
    screen:Option<Rect>,
    /// 指针在窗口内的逻辑坐标（来自全局光标，不是 egui 的 hover_pos）。
    /// egui 的 hover_pos 只在指针位于岛仔窗口内部时才有值，而折叠态只有 45px 高，
    /// 指针绝大多数时间在外面 —— 那样液态玻璃的镜面高光就永远是死的。
    cursor_win:Option<egui::Pos2>,
    pub(crate) settings_focus_requested:bool,
    /// 上次发给设置窗口的系统主题；重复 SetTheme 会让 DWM 重描窗口阴影，聚焦时表现为闪动。
    pub(crate) settings_window_theme_sent:Option<bool>,
    pub(crate) settings_tab:usize,
    pub(crate) settings_category:usize,
    pub messenger_statuses:std::collections::HashMap<Messenger,String>,
    pub(crate) notification_apps:model::NotificationApps,
    /// 手机通知聚合：标题 -> (条数, 最后到达时间)。
    pub(crate) phone_counts:std::collections::HashMap<String,(u32,f64)>,
    /// 手机 App 图标纹理缓存：文件名 -> TextureHandle。
    pub(crate) phone_icons:std::collections::HashMap<String,eframe::egui::TextureHandle>,
    /// 手机连接通知的来源 App 名单（`phone-apps.json`，支持热重载）。
    pub(crate) phone_apps:crate::model::PhoneApps,
    /// 液态玻璃参数弹窗的开关（设置 → 岛体外观 → 配置液态玻璃）。
    pub(crate) liquid_cfg_open:bool,
    /// 液态玻璃配置窗口的功能分页（0=材质光学 1=高光 2=动效性能）。
    pub(crate) liquid_cfg_tab:u8,
    /// 「自定义与集成」页的分类分页（0=网易云 1=手机 2=浏览器 3=MAA），不写 settings.txt。
    pub(crate) custom_cfg_tab:u8,
    /// 液态玻璃配置弹窗里的「预览形态」：false=展开态（默认，弹窗开着时强制展开），
    /// true=收起态（强制收回胶囊）。只影响调参时的取景，不写入 settings.txt。
    pub(crate) liquid_preview_collapsed:bool,
    /// 浏览器下载偏好（`bridge.json`，桥宿主与设置页共用）。
    pub(crate) browser_prefs:crate::model::BridgePrefs,
    /// MAA（明日方舟助手）对接状态（日志跟随、进度追踪、胶囊、偏好）。
    pub(crate) maa:crate::state::MaaState,
    /// 状态胶囊的图标缓存（RefCell：渲染时借用 &self 也要能取图）。
    pub(crate) status_icons:std::cell::RefCell<crate::icons::Cache>,
    /// 上次看到的手机电量（None=尚未初始化，用于断开/重连/低电/充满提示）。
    pub(crate) phone_last:Option<Option<u8>>,
    /// 上次看到的本机电量，用于本机低电 / 充满提示。
    pub(crate) pc_last:Option<Option<u8>>,
    /// 会议勿扰与通知规则状态（从 App 拆出的第一块 SubState）。
    pub(crate) meeting:crate::state::MeetingState,
    /// 通知铃铛与「稍后提醒」队列（SubState）。
    pub(crate) bell:crate::state::BellState,
    /// 剪贴板列表快照：(版本号, 共享列表)。只在版本变化时重建，避免每帧克隆整份历史。
    pub(crate) clip_snapshot: (u64, std::sync::Arc<Vec<crate::clipboard::Clip>>),
    /// 置物架剪贴板文字处理（翻译/润色/提取待办）状态与 API 配置。
    pub(crate) smart_shelf: crate::shelf_smart::SmartShelf,
    pub(crate) shelf_api: crate::shelf_smart::ShelfApi,
    /// 剪贴板图片缩略图纹理，按 PNG 文件名缓存；历史条目消失时回收。
    pub(crate) clip_thumbs: std::collections::HashMap<String, egui::TextureHandle>,
    /// 关键词缓存：(源字符串, 小写词表)。命中判断在绘制路径上，不能每次都 split + 小写。
    pub(crate) keyword_src: String,
    pub(crate) keywords: Vec<String>,
    /// 已经提醒过的「额度窗口」（id + 窗口名），回到阈值以上会移除、下次可再提醒。
    pub(crate) quota_alerted: std::collections::HashSet<(String,String)>,
    /// 上次检查额度阈值的时刻（每 30 秒一次）。
    pub(crate) quota_checked_at: f64,
    /// 已经弹过岛上提醒的 AI 审批请求 id（避免每帧重复弹）。
    pub(crate) agent_alerted: std::collections::HashSet<u64>,
    /// AI 会话在岛胶囊状态区的常驻条目（由 agent_readonly / agent_session 扫描生成）。
    pub(crate) agent_status_live: Vec<crate::island_status::Status>,
    /// 还没凑满一分钟的专注秒数，攒够就写进 focus-stats.json。
    pub(crate) focus_pending:f32,
    /// 今日专注分钟数与连续天数（每分钟更新一次，别每帧读盘）。
    pub(crate) focus_today_min:u32,
    pub(crate) focus_streak_days:u32,
    /// 状态总线当前存活的状态，用于常驻区并排显示。
    pub(crate) status_live:Vec<crate::island_status::Status>,
    /// 渲染只读的状态快照，由 `statuses_for_render()` 从上面三类来源重建。
    pub(crate) status_snapshot:crate::status::Snapshot,
    /// 通用状态总线读取器。
    pub(crate) island_status:crate::island_status::Reader,
    pub(crate) subpage:Option<usize>,
    pub(crate) task_dialog:Option<crate::extras::TaskDraft>,
    /// AI 工具审批面板是否在岛内展开（替代原来的提醒卡片入口）。
    pub(crate) approval_open: bool,
    pub(crate) approval_answer_open: bool,
    pub(crate) approval_answer_buf: String,
    pub(crate) approval_selected: usize,
    pub(crate) approval_more_open: bool,
    /// 分类通知展开页：0=全部 1=应用 2=Agent 3=邮箱。
    pub(crate) notifications_open: bool,
    pub(crate) notifications_tab: u8,
    pub(crate) notifications_scroll: usize,
    pub listener_status: String,
    pub(crate) notice: Option<Alert>,
    pub(crate) hud_notice: Option<Alert>,
    hud_alpha: f32,
    notice_width: Spring,
    pub(crate) notice_details: bool,
    pub pending_messengers:Vec<Unread>,
    messenger_scroll: f32,
    pub(crate) alerts: std::collections::VecDeque<Alert>,
    pub(crate) history: std::collections::VecDeque<Alert>,
    pub(crate) pending: Vec<Cmd>,
    pub(crate) todo_first: usize,
    /// 待办列表可滚动的最大起始位置（按实际行高动态计算，替代固定的 len-3）。
    pub(crate) todo_scroll_max: usize,
    pub(crate) todo_choosing: bool,
    pub(crate) pet: crate::pet::Pet,
    pub(crate) last_drink: Option<(u32, usize)>,
    // 其它
    toast: Option<(String, f64)>,
    toast_below: bool,
    /// say() 之后下一帧把起点对齐到当前帧时间（模态文件对话框会阻塞 UI 循环）。
    toast_align: bool,
    last_input: f64,
    system_idle: Option<f64>,
    last_cursor: Option<Pos2>,
    pet_a: f32,
    last_t: Option<f64>,
    pub(crate) t: f64,
    pub(crate) dt: f32,
    pub(crate) today: String,
    pub(crate) current_hour: usize,
    pub(crate) cursor_local: Option<Pos2>,
    started: bool,
    /// v0.5.4：音量条展示值（拖动时先用本地值，随后跟上系统回报）。
    pub(crate) volume_ui: Option<(u32, bool)>,
    /// 拖动/滚轮刚改过音量，这段时间内系统回声不再单独弹一条。
    pub(crate) volume_quiet_until: f64,
    /// 音量条填充的缓动量（0..1），让数值变化有「量感」。
    pub(crate) volume_a: f32,
    pub(crate) music_volume_ui: Option<(u32,bool)>,
    pub(crate) music_volume_quiet_until: f64,
    pub(crate) music_volume_open: bool,
    /// 拖动进度条松手后先用本地目标值显示：播放器回报新位置有延迟，等追上、换歌或超时再交还（来自 PR #162）。
    pub(crate) music_seek_ui: Option<(f64,String)>,
    pub(crate) music_seek_quiet_until: f64,
    /// 点了上一首 / 下一首的时刻：先本地把进度归零，等播放器报回新歌位置再交还。
    pub(crate) music_restart_at: Option<f64>,
    /// 上一次看到的蓝牙设备，用来只在连接/断开时提示一次。
    pub(crate) bt_shown: Vec<crate::bt::Device>,
    bt_initialized: bool,
    /// v0.5.5：邮件账号、最近邮件与设置表单。
    pub(crate) mail: MailState,
    /// 上游插件通知 UI/宿主（sdk-js；材质插件不启用）。
    /// 插件设置页当前选中的插件 ID。
    pub(crate) settings_plugin: Option<String>,
    pub(crate) plugin_notice_ui: crate::plugin_notice_ui::NoticeUi,
    pub(crate) plugin_notice_host: crate::plugin_notice_settings::NoticeHost,
    /// 本地插件包宿主（sdk-js/sdk-wasm）。
    pub(crate) plugins: crate::local_plugins::LocalPlugins,
    /// 岛内详情与独立阅读窗口各保留一份排版缓存。
    mail_lines_cache: Vec<(std::sync::Arc<str>, std::sync::Arc<str>, u32, std::sync::Arc<Vec<crate::mail_format::Line>>)>,
    /// v0.5.6：日历（CalDAV）配置、未来 24 小时事件与设置表单。
    /// 上游日历按日期浏览的过渡槽。
    pub(crate) hold_slot: f32,
    /// 图钉「保持展开」：完全展开时的版面高度与手动锁定状态。
    /// 切页时页面高度目标会变，用一根独立弹簧跟随，开合进度不会倒退造成顶栏跳动。
    pub(crate) page_height: Spring,
    hold_open: bool,
    pub(crate) calendar: CalendarState,
    pub task_calendar: TaskCalendarState,
    pub(crate) quota: crate::quota_ui::State,
    /// 天气页的当前数据与后台拉取状态。
    pub(crate) weather: crate::weather::State,
    /// 系统性能采样（上游 v0.6.70 性能页）。
    pub(crate) performance: crate::performance::Monitor,
    /// 无线设备页状态（上游 v0.6.70）。
    pub(crate) wireless_devices: Vec<crate::bt::Device>,
    pub(crate) wireless_offset: usize,
    pub(crate) wireless_focus: Option<String>,
    pub(crate) wireless_enter_at: Option<f64>,
    pub(crate) wireless_fx: std::collections::HashMap<String,crate::bluetooth_ui::WirelessFx>,
    pub(crate) wireless_alerted: std::collections::HashMap<(String,&'static str),f64>,
    pub(crate) wireless_seen_at: std::collections::HashMap<String,f64>,
    pub(crate) weather_source: crate::weather_source_ui::State,
    pub(crate) updates: crate::updates::State,
    pub(crate) resident: bar::Motion,
    pub(crate) resident_power: (Option<u8>,bool),
    /// 手机连接上报的电量；与本机电量各自独立，互不影响。
    pub(crate) phone_resident: (Option<u8>,bool),
    /// 手机连接电量读取器（本地文件轮询）。
    #[allow(dead_code)]
    pub wechat_status:String,
}

mod app_calendar;
mod app_focus;
mod app_mail;
mod app_music;
mod app_navigation;
mod app_notification;
mod app_plugins;
mod app_quota;
mod app_settings;
mod app_system;

mod app_ctl;
mod app_frame;
mod app_input;
mod app_paint;

impl App {
    pub fn new(ctx: &egui::Context, opts: Options) -> Self {
        // 液态玻璃的深/浅材质跟壁纸走。开机抓屏尚未就绪时会采到过渡暗帧、
        // 把玻璃判成黑色且不易恢复；用壁纸文件亮度播种锚值，第一帧就正确。
        // 壁纸读不到时保持默认 0.85（浅色），不影响非液态皮肤。
        if let Some(v) = crate::wallpaper::luma() {
            crate::gpu_glass::seed_theme_luma(v);
            crate::wgc::seed_theme_luma(v);
        }
        theme::load_fonts(ctx);
        egui_extras::install_image_loaders(ctx);
        ctx.set_theme(egui::ThemePreference::Dark);
        ctx.set_visuals(egui::Visuals::dark());
        ctx.all_styles_mut(|s| {
            s.interaction.selectable_labels = false;
            s.visuals.text_cursor.stroke = egui::Stroke::new(1.5_f32, theme::BLUE);
            s.visuals.selection.bg_fill = theme::alpha_blue(0.45);
            // 0.35 字体栅格化退回 0.31 观感：新引入的 skrifa hinting 会把中文字形
            // 垂直压小（实测 uv_h 14→12，表现为"字变小/高低不齐/笔画变形"），
            // subpixel_binning 让笔画粗细不均。两者都是 0.35 新增、0.31 没有，
            // 全部关闭以恢复迁移前用户熟悉的清晰度（2026-11-21 用户实机确认）。
            // 测试构建保留 0.35 默认值：UI 测试大量断言具体坐标/文本边界，
            // 字形变大后布局偏移会让这些断言失效；测试目的是逻辑而非字形像素。
            #[cfg(not(test))]
            {
                s.visuals.text_options.font_hinting = false;
                s.visuals.text_options.subpixel_binning = false;
            }
        });
        let settings = model::Settings::load();
        // settings 稍后 move 进结构体，先取出自动更新开关供 updates::State::load 使用。
        let auto_update_at_start = settings.auto_update;
        crate::locale::set(settings.language);
        // 专注统计只在启动和每分钟更新，构造前先取一次。
        let (focus_today, focus_streak)=crate::extras::focus_summary();
        // 邮件面板上次选的账号：结构体里 `settings` 会被 move，先取出来。
        let saved_mail_filter = settings.mail_filter.clone();
        let clipboard_on = settings.clipboard_history;
        let (bw, bh) = if settings.minimal { (BAR_W_MIN, BAR_H_MIN) } else { (BAR_W, BAR_H) };
        let focus_seconds=settings.focus_minutes as f32*60.0;
        let initial_lyrics=settings.lyrics_enabled;
        #[cfg(feature="sdk-js")]
        let plugins = crate::local_plugins::LocalPlugins::open(model::config_dir().join("local-plugins"));
        #[cfg(feature="sdk-js")]
        let status_pages: Vec<_> = plugins.status_pages().map(|(id, name)| (id.to_owned(), name.to_owned())).collect();
        #[cfg(not(feature="sdk-js"))]
        let status_pages = [];
        let initial_page = Self::visible_navigation_pages(&settings, &status_pages).next().unwrap_or(MUSIC_PAGE);
        let weather_source=crate::weather_source_ui::State::load();
        let mut weather=crate::weather::State::load(&settings.weather_city,settings.weather_position.as_ref());
        if weather_source.displayed==crate::weather_source_ui::Provider::Qweather {weather.snapshot=weather_source.runtime.snapshot();}
        Self {
            #[cfg(windows)]
            wireless_enhancement: crate::bt::halo_component::Component::load(model::config_dir().join("wireless-battery")),
            #[cfg(feature="sdk-js")]
            plugin_keyboard: None,
            #[cfg(feature="sdk-js")]
            visible_plugin_pins: Vec::new(),
            #[cfg(feature="sdk-js")]
            pinned_entry_rects: Vec::new(),
            #[cfg(feature="sdk-js")]
            pinned_return_page: None,
            #[cfg(feature="sdk-js")]
            pinned_frame: PinnedFrame::default(),
            #[cfg(feature="sdk-js")]
            pinned_was_animating: false,
            opts,
            settings,
            hold_slot: 0.0,
            hold_open: false,
            todos: model::TodoList::load(),
            water: model::Water::default(),
            shelf: model::Shelf::load(),
            w: Spring::new(bw, CLOSE.0, CLOSE.1),
            h: Spring::new(bh, CLOSE.0, CLOSE.1),
            page_height: Spring::new(PH + PAGE_SHORTCUT_ROW_H, SWELL_K.0, SWELL_K.1),
            open: false,
            hover_since: None,
            leave_since: None,
            hover_open_area: None,
            hover_lock: false,
            reveal: 0.0,
            position_drag: None,
            drag_glide: None,
            drag_lift: anim::Spring::new(0.0, LIFT_K.0, LIFT_K.1),
            drag_stretch: anim::Spring::new(0.0, 260.0, 0.6),
            center_locked: false,
            center_lock_at: -10.0,
            center_guide: 0.0,
            center_lock_a: 0.0,
            seam_guide: 0.0,
            crossed_at: f64::NEG_INFINITY,
            grip_hover_since: None,
            page: initial_page,
            page_from: initial_page,
            page_from_offset: 0.0,
            page_from_opacity: 0.0,
            page_from_title_opacity: 0.0,
            #[cfg(feature="sdk-js")]
            status_pages,
            #[cfg(feature="sdk-js")]
            plugin_canvas_frame: None,
            #[cfg(feature="sdk-js")]
            plugin_form_focused: false,
            #[cfg(feature="sdk-js")]
            pinned_displays: Vec::new(),
            #[cfg(feature="sdk-js")]
            pinned_horizontal_width: WIN_W,
            page_scroll_area: None,
            page_to_offset: 0.0,
            page_t0: -10.0,
            old_page_render: false,
            was_open: false,
            mail_tab: anim::Spring::new(0.0, 300.0, 0.5),
            dots: std::array::from_fn(|i| Spring::new(if i == initial_page { 16.0 } else { 4.0 }, 380.0, 0.86)),
            #[cfg(feature="sdk-js")]
            status_dots: Vec::new(),
            wheel: WheelAccumulator::default(),
            wheel_page_at: -1.0,
            #[cfg(all(windows, feature="sdk-js"))]
            plugin_file_drop: Default::default(),
            #[cfg(all(windows, feature="sdk-js"))]
            codex_live: Default::default(),
            #[cfg(all(windows, feature="sdk-js"))]
            codex_panel: Default::default(),
            drag_hot: false,
            drag_departing: false,
            drag_a: 0.0,
            drag_saved: None,
            shelf_scroll: Spring::new(0.0, 300.0, 0.9),
            shelf_first: 0,
            shelf_menu_rect: None,
            shelf_x: HashMap::new(),
            shelf_born: HashMap::new(),
            icons: Default::default(), avoidance: Default::default(),
            confirm_clear: None,
            shelf_tab: 0,
            clipboard: crate::clipboard::Shared::new(clipboard_on),
            clip_first: 0,
            clip_confirm_clear: None,
            clip_query: String::new(),
            clip_search_focus: false,
            clip_search_open: false,
            clip_typing: false,
            clip_sel: 0,
            liquid_search_state: 0,
            liquid_search_ptr: Pos2::ZERO,
            liquid_search_last_ptr: Pos2::ZERO,
            // ω=11 → k=121，ζ=0.72（ DEFAULT_PARAMS）。初值收起态：半宽半高=1。
            ls_cx: Spring::new(0.0, 121.0, 0.72),
            ls_cy: Spring::new(0.0, 121.0, 0.72),
            ls_bx: Spring::new(1.0, 121.0, 0.72),
            ls_by: Spring::new(1.0, 121.0, 0.72),
            ls_k: Spring::new(64.0, 121.0, 0.72),
            ls_cont: Spring::new(0.0, 121.0, 0.72),
            water_ring: Spring::new(0.0, 120.0, 0.9),
            water_ml: 0.0,
            water_view: 0,
            water_view_t: Spring::new(0.0, 200.0, 0.9),
            sit_view_t: Spring::new(0.0, 200.0, 0.9),
            sit_mode: false,
            health_time: false,
            remind_t: Spring::new(1.0, 400.0, 0.8),
            last_reminder: 0.0,
            health_pending: model::load_health_pending(),
            fullscreen_hidden: false,
            hotkey_waiting_for_mouse: false,
            sit_start: 0.0,
            sit_t: Spring::new(1.0, 400.0, 0.8),
            time_island: Default::default(),
            pomo: Pomo { phase: Phase::Focus, remaining: focus_seconds, running: false, completion_pending: false }, settings_editing:false,
            ring_shown: Spring::new(1.0, 160.0, 0.95),
            reset_spin: Spring::new(0.0, 160.0, 0.82),
            adding: false,
            todo_input_focused: false,
            todo_input_rect: None,
            todo_ime_active: false,
            todo_ime_frame: false,
            editing: None,
            buf: String::new(),
            todo_pop: Spring::new(0.0, 500.0, 0.45),
            ly: LyricsState::default(),
            ly_worker: None,
            show_lyrics: initial_lyrics,
            island_lyric_layout: None,
            #[cfg(feature="sdk-js")]
            island_lyric_style_map: Vec::new(),
            island_lyric_cache: None,
            island_lyric_scroll: None,
            island_lyric_scroll_key: (None,String::new()),
            island_lyric_scroll_start: 0.0,
            media_anchor: (String::new(), 0.0, 0.0, false),
            player:crate::state::MediaState::default(),
            music_artwork: None,
            forced_open_until:0.0,
            mouse_passthrough_enabled: false,
            #[cfg(windows)]
            island_hotkey_error: false,
            ctl_appear:std::array::from_fn(|_|anim::Spring::new(0.0,CTL_APPEAR.0,CTL_APPEAR.1)),
            ctl_press:std::array::from_fn(|_|anim::Spring::new(0.0,CTL_PRESS.0,CTL_PRESS.1)),
            ctl_hover:std::array::from_fn(|_|anim::Spring::new(0.0,300.0,1.0)),
            music_seek_drag:None,
            seek_drag:anim::Spring::new(0.0,1000.0,1.0),
            ctl_gpu:[false; CTL_N],
            ctl_down:false,
            settings_open:false,
            settings_window:std::sync::Arc::new(std::sync::Mutex::new(crate::settings_window::State::load())),
            displays:Vec::new(),
            browser_at_top:false,
            browser_minimal_active:false,
            glass_tint:0.0,
            fluid:Default::default(),
            fluid_origin:Pos2::ZERO,
            fluid_art:None,
            fluid_title:String::new(),
            screen:None,
            settings_focus_requested:false,
            settings_window_theme_sent:None,
            settings_tab:0,
            settings_category:0,
            messenger_statuses:Default::default(),
            notification_apps:model::NotificationApps::load(),
            subpage:None,
            task_dialog:None,
            approval_open: false,
            approval_answer_open: false,
            approval_answer_buf: String::new(),
            approval_selected: 0,
            approval_more_open: false,
            notifications_open: false,
            notifications_tab: 0,
            notifications_scroll: 0,
            fluid_tex:None,
            fluid_tex_state:None,
            liquid_k:1.0,
            glass_tick:0,
            pill_still_since:None,
            deep_sleep:false,
            workset_trim_at:0.0,
            workset_quiet_since:None,
            pet_anim_t:0.0,
            glass_morph:0.0,
            last_progress:0.0,
            window_origin:[0.0,0.0],
            cursor_win:None,
            wechat_status:String::new(),
            phone_counts:Default::default(),
            phone_icons:Default::default(),
            phone_apps:model::PhoneApps::load(),
            liquid_cfg_open:false,
            liquid_cfg_tab:0,
            custom_cfg_tab:0,
            liquid_preview_collapsed:false,
            browser_prefs:model::BridgePrefs::load(),
            maa:crate::state::MaaState::default(),
            status_icons:Default::default(),
            meeting:crate::state::MeetingState::default(),
            clip_snapshot:(u64::MAX,std::sync::Arc::new(Vec::new())),
            smart_shelf: Default::default(),
            shelf_api: Default::default(),
            clip_thumbs:std::collections::HashMap::new(),
            keyword_src:String::new(),
            keywords:Vec::new(),
            quota_alerted:Default::default(),
            quota_checked_at:0.0,
            agent_alerted:Default::default(),
            agent_status_live:Vec::new(),
            phone_last:None,
            pc_last:None,
            bell:crate::state::BellState::default(),
            focus_pending:0.0,
            focus_today_min:focus_today,
            focus_streak_days:focus_streak,
            status_live:Vec::new(), status_snapshot:crate::status::Snapshot::default(),
            island_status:Default::default(),
            listener_status: crate::t!("app.not_connected").into(),
            notice: None, hud_notice: None, hud_alpha: 0.0, notice_width:Spring::new(0.0,CLOSE.0,CLOSE.1), notice_details:false, pending_messengers:Vec::new(), messenger_scroll:0.0, alerts: Default::default(), history: Default::default(), pending: vec![],
            todo_first: 0, todo_scroll_max: 0, todo_choosing: false, pet: Default::default(), last_drink: None,
            toast: None, toast_below: false, toast_align: false,
            last_input: 0.0, system_idle: None,
            last_cursor: None,
            pet_a: 0.0,
            last_t: None,
            t: 0.0,
            dt: 0.0,
            today: String::new(), current_hour: 0,
            cursor_local: None,
            started: false,
            volume_ui: None,
            volume_quiet_until: 0.0,
            volume_a: 0.0,
            music_volume_ui: None,
            music_volume_quiet_until: 0.0,
            music_volume_open: false,
            music_seek_ui: None,
            music_seek_quiet_until: 0.0,
            music_restart_at: None,
            bt_shown: Vec::new(),
            bt_initialized: false,
            mail: {
                // 邮件面板记住上次选的账号：State 有私有字段，只能先默认构造再赋值。
                let mut manage = crate::mail_manage_ui::State::default();
                if !saved_mail_filter.is_empty() { manage.account_filter = Some(saved_mail_filter); }
                MailState { accounts: mail::load_accounts(), manage, ..Default::default() }
            },
            settings_plugin: None,
            plugin_notice_ui: Default::default(),
            plugin_notice_host: Default::default(),
            plugins: crate::local_plugins::LocalPlugins::open(model::config_dir().join("local-plugins")),
            mail_lines_cache: Vec::new(),
           calendar: CalendarState::load(), task_calendar: TaskCalendarState::load(),
            quota: crate::quota_ui::State::load(),
            weather,
            performance: Default::default(),
            wireless_devices: Vec::new(), wireless_offset: 0, wireless_focus: None, wireless_enter_at: None,
            wireless_fx: Default::default(), wireless_alerted: Default::default(), wireless_seen_at: Default::default(),
            weather_source,
            updates: crate::updates::State::load(model::config_dir().join("update-check.json"), auto_update_at_start),
            resident: Default::default(), resident_power:(None,false), phone_resident:(None,false), 
        }
    }

    /// 侧边常驻插件请求的水平宽度（上游同名测试 API）。
    #[cfg(test)]
    pub fn requested_horizontal_width(&self) -> f32 {
        #[cfg(feature = "sdk-js")] { self.pinned_horizontal_width }
        #[cfg(not(feature = "sdk-js"))] { crate::app::WIN_W }
    }

    pub fn say(&mut self, msg: impl Into<String>) {
        self.toast = Some((msg.into(), self.t));
        self.toast_below = false;
        self.toast_align = true;
    }

    pub fn messenger_unavailable(&mut self, message: impl Into<String>) {
        self.say(message);
        self.toast_below = true;
    }

    // ---------- 功能模块：页面开关即模块开关，关闭后页面隐藏、后台同步和提醒一并停止 ----------

    fn visible_navigation_pages<'a>(
        settings: &'a model::Settings,
        status_pages: &'a [(String, String)],
    ) -> impl Iterator<Item=usize> + 'a {
        use model::OrderedPage;
        model::ordered_pages(&settings.page_order, &settings.plugin_page_order, status_pages.iter().map(|(id, _)| id.as_str()))
            .filter_map(move |page| match page {
                OrderedPage::Builtin(page) => settings.visible_pages[page].then_some(page),
                OrderedPage::Plugin(id) => status_pages.iter().position(|(source, _)| source == id)
                    .map(|index| PAGE_NAMES.len() + index),
            })
    }


    /// OLED 像素偏移只在收起动画完成、没有鼠标交互、不在编辑时移动；
    /// 展开、点击、拖拽时保持当前位置，避免面板内容和位移一起跳。
    pub fn oled_shift_idle(&self,ctx:&egui::Context) -> bool {
        crate::oled_shift::should_move(self.open, self.position_drag.is_some() || self.drag_glide.is_some(), self.is_editing())
            && self.hover_since.is_none() && !self.drag_hot
            && self.w.settled(PW) && self.h.settled(self.expanded_height())
            && self.drag_lift.settled(1.0) && self.drag_stretch.settled(1.0)
            && ctx.input(|i|!i.pointer.any_down() && !i.pointer.any_pressed() && i.raw.hovered_files.is_empty())
    }

    /// 带过渡地切到某页。`dir` > 0 表示内容从右侧进入。
    pub(crate) fn go(&mut self, page: usize, dir: f32) {
        if !self.module_on(page) { return; }
        #[cfg(feature="sdk-js")]
        if self.pinned_return_page.take().is_some() { self.plugins.clear_pinned_entry(); }
        if page == self.page { return; }
        #[cfg(feature="sdk-js")]
        self.plugins.cancel_browser_link();
        self.turn_to_page(page,dir);
    }

    fn messenger_badge_rect(&self,win:Rect,panel:Rect)->Option<Rect>{
        if self.unread_count()==0 || self.browser_minimal_active && !self.open {return None;}
        // 完整横幅已包含该来源图标。歌词模式和横幅收起后使用常驻入口。
        if !self.open && !self.compact_notices() && self.unread_count()==1 && self.pending_messengers.len()==1
            && self.notice.as_ref().and_then(|a|a.messenger())==self.pending_messengers.first().map(|u|u.source){return None;}
        let bounds=self.screen.map_or(win,|screen|screen.intersect(win));
        let appear=self.messenger_appear();
        if appear>0.02 {
            // 展开：贴在面板外侧、顶端对齐的竖向胶囊；顶部停靠和左停靠在右边，右停靠在左边。
            let full=self.island_rect(win,PW,self.page_height.pos);
            // 顶部停靠时面板贴着屏幕上沿，胶囊往下让一点，圆顶不会被屏幕边切掉。
            let inset=self.unread_top_inset();
            let height=self.unread_capsule_height(full.height()-inset);
            let left=self.dock()==model::Dock::Right || !self.side() && full.right()+UNREAD_GAP+UNREAD_W>bounds.right();
            // 胶囊在展开后的中心原地显现，避免跟着岛体边缘越过终点再弹回来。
            let cx=if left {full.left()-UNREAD_GAP-UNREAD_W/2.0}else{full.right()+UNREAD_GAP+UNREAD_W/2.0};
            let center=Pos2::new(cx,full.top()+inset+height/2.0);
            return Some(Rect::from_center_size(center,Vec2::new(UNREAD_W,height)*appear));
        }
        // 极简刘海：横幅照常弹出，收起后只留细线，未读不常挂在线条上；展开岛体时在面板旁出现。
        if self.effective_minimal(){return None;}
        let scale=self.messenger_stack_appear();
        if scale<0.02 || self.open && (self.calendar.draft.is_some() || self.task_dialog.is_some()){return None;}
        let side_column=self.side() && self.notice.is_none();
        let length=self.unread_stack_len(!side_column);
        let (width,height)=if side_column {(32.0,length)}else{(length,BAR_H)};
        let (width,height)=(width*scale,height*scale);
        let (x,y)=if side_column {
            (panel.center().x-width/2.0,panel.bottom())
        }else{
            let right=panel.right()+self.notice_width.pos;
            let y=if self.notice.is_some() && !self.compact_notices(){panel.center().y-BAR_H/2.0}else{panel.top()};
            (if !self.side() || right+width<=bounds.right(){right}else{panel.left()-width},y)
        };
        Some(Rect::from_min_size(Pos2::new(x,y),Vec2::new(width,height)))
    }

    /// 插件材质生效时的材质规格（玻璃透镜皮肤由内置透镜接管，不使用插件材质）。
    #[cfg(all(windows, feature="sdk-js"))]
    fn active_plugin_material(&self) -> Option<crate::local_plugins::MaterialSpec<'_>> {
        // 编译失败、不是可渲染的 WGSL 转译材质、或 runtime 建 PS/VS 失败时按「未启用」
        // 处理，让 effective_skin / needs_glass_pass 回退基础皮肤，而不是落回内置玻璃 pass。
        if !crate::local_plugins::material_d3d11::usable() { return None; }
        self.plugins.active_material()
    }

    /// 当前激活材质是否声明需要控件数据（`material.controls`）。
    #[cfg(all(windows, feature="sdk-js"))]
    pub(crate) fn material_controls_requested(&self) -> bool {
        self.active_plugin_material().is_some_and(|spec| spec.controls)
    }
    #[cfg(not(all(windows, feature="sdk-js")))]
    pub(crate) fn material_controls_requested(&self) -> bool { false }

    /// 当前激活材质声明的投影强度（`material.shadow`，0..1.5）；未声明返回 None。
    #[cfg(all(windows, feature="sdk-js"))]
    pub(crate) fn material_shadow(&self) -> Option<f32> {
        self.active_plugin_material().and_then(|spec| spec.shadow)
    }
    #[cfg(not(all(windows, feature="sdk-js")))]
    pub(crate) fn material_shadow(&self) -> Option<f32> { None }

    /// 当前插件材质是否只在岛体外圈叠加特效（如跑马灯）：不接管岛体外观，
    /// 基础皮肤继续画岛体与常规前景，材质 pass 只负责外圈。
    pub(crate) fn material_overlay(&self) -> bool {
        #[cfg(all(windows, feature="sdk-js"))]
        {
            self.active_plugin_material().is_some_and(|spec| {
                !spec.glass_foreground && !crate::gpu_glass::material_covers_body().unwrap_or(true)
            })
        }
        #[cfg(not(all(windows, feature="sdk-js")))]
        { false }
    }

    /// 当前渲染实际使用的基础皮肤：整套外观型插件材质接管为「插件材质」，
    /// 仅外圈叠加型材质保留用户选择的皮肤（不再把 settings.skin 锁死成插件材质）。
    pub fn effective_skin(&self) -> model::Skin {
        #[cfg(all(windows, feature="sdk-js"))]
        if let Some(spec) = self.active_plugin_material() {
            // 插件材质优先于皮肤（包括玻璃透镜）：整套外观型接管岛体外观。
            if spec.glass_foreground || crate::gpu_glass::material_covers_body().unwrap_or(true) {
                return model::Skin::PluginMaterial;
            }
        }
        self.settings.skin
    }

    /// 是否有玻璃/材质 pass 要绘制（需要 WGC 底片与岛体几何）。
    pub fn needs_glass_pass(&self) -> bool {
        if self.effective_skin().is_gpu_glass() { return true; }
        #[cfg(all(windows, feature="sdk-js"))]
        { self.active_plugin_material().is_some() }
        #[cfg(not(all(windows, feature="sdk-js")))]
        { false }
    }

    /// 前景是否走「玻璃/半透明控件」风格：只有液态玻璃会由 HLSL 玻璃 pass
    /// 真正绘制控件透镜，此时 egui 侧只画图标、交给 GPU 出玻璃底与 hover。
    /// 玻璃透镜（内置棚灯 HLSL，只画岛体不画控件）前景走普通皮肤样式——
    /// egui 画黑色圆底 + hover 提亮，否则 hover 与底层圆会「消失」。
    /// 整套外观型插件材质按清单 `material.foreground`（skin 默认 / glass）判定；
    /// 仅外圈叠加型材质不接管前景，沿用基础皮肤自己的样式。
    pub(crate) fn glassy(&self)->bool{
        #[cfg(all(windows, feature="sdk-js"))]
        if let Some(spec) = self.active_plugin_material() {
            if spec.glass_foreground || crate::gpu_glass::material_covers_body().unwrap_or(true) {
                return spec.glass_foreground;
            }
        }
        matches!(self.effective_skin(), model::Skin::Liquid | model::Skin::PluginMaterial)
    }

    /// D3D11 HLSL 玻璃 pass 是否绘制「控件透镜与融球水滴」——只有液态玻璃的内置
    /// glass.hlsl 会处理 crect/cprm/cstyle 控件数组。玻璃透镜虽也走 HLSL（glass_lens_ps.bin），
    /// 但那个 PS 只画岛体棚灯光学（数组只是共享布局的声明，fs 里从未使用），不画控件透镜；
    /// 因此这里必须为 false，`ctl_glass_ready_for_controls` 才能让 egui 画回圆底与 hover。
    /// 岛体本身的透镜渲染由独立的 `gpu_glass::lens_hlsl` 标志控制，不受此处影响。
    pub(crate) fn hlsl_glass_pass(&self)->bool{
        match self.effective_skin() {
            model::Skin::Liquid => true,
            // 玻璃透镜 HLSL PS 只画岛体，不画控件透镜 → 前景控件走 egui 矢量兜底。
            model::Skin::GlassLens => false,
            model::Skin::PluginMaterial => {
                #[cfg(all(windows, feature="sdk-js"))]
                { self.plugins.active_material().is_none() || self.material_overlay() }
                #[cfg(not(all(windows, feature="sdk-js")))]
                { true }
            }
            _ => false,
        }
    }

    // ---------------------------------------------------------------
    // 顶栏：电池 + 日期 + 时钟。药丸里的电池与时钟会「飞」到顶栏位置（共享元素过渡）。
    // ---------------------------------------------------------------
    /// 降级圆环的固定宽度。实际形态由 `status_render_modes()` 按宽度判定。
    pub(crate) const STATUS_RING_W: f32 = 24.0;
    fn nav(&mut self, c: &Card) {
        let all_pages: Vec<_>=self.navigation_pages().collect();
        if all_pages.len()<2 { return; }
        let shortcuts = self.page_shortcuts_enabled();
        if self.nav_arrows_visible() {
        let arrow_y=self.nav_arrow_y();
        let l = c.hit(8.0, arrow_y-13.0, 26.0, 26.0, "nav-l");
        let r = c.hit(385.0, arrow_y-13.0, 26.0, 26.0, "nav-r");
        let (lh, _lp) = c.hover_t(&l);
        let (rh, _rp) = c.hover_t(&r);
        // 缩放与「玻璃是否已经由 GPU 画」都交给控件弹簧/控件表，按下的小回弹
        // 现在由弹簧给（k=300、ζ=0.5），不再手写 1-0.08*press。
        let glass=self.glassy();
        let (sl, gl)=(self.ctl_scale(Ctl::NavL), self.ctl_on_gpu(Ctl::NavL));
        let (sr, gr)=(self.ctl_scale(Ctl::NavR), self.ctl_on_gpu(Ctl::NavR));
        paint::chevron(c, 21.0, arrow_y, -1.0, lh, sl, glass, gl);
        paint::chevron(c, 398.0, arrow_y, 1.0, rh, sr, glass, gr);
        if l.clicked() { self.navigate_page(false); }
        if r.clicked() { self.navigate_page(true); }        }
        let gap = if shortcuts { 3.0 } else { 4.0 };
        let dot_scale = if shortcuts { 0.75 } else { 1.0 };
        let dot_size = 4.0 * dot_scale;
        let dot_y = if shortcuts {
            self.page_height.pos - PAGE_SHORTCUT_ROW_H / 2.0
        } else {
            self.page_height.pos - 7.2
        };
        let dot_w=|page:usize|->f32 {
            if page<PAGE_NAMES.len() { self.dots[page].pos }
            else {
                // 弹簧还没建好时按上游的兜底：当前页画 16，其余画 4。
                #[cfg(feature="sdk-js")]
                { self.status_dots.get(page-PAGE_NAMES.len())
                    .map_or(if page==self.page {16.0}else{4.0}, |d|d.pos) }
                #[cfg(not(feature="sdk-js"))]
                { if page==self.page {16.0}else{4.0} }
            }
        };
        // [daozai-custom] 快捷行模式原来固定只画 PAGE_NAMES.len() 个点：插件状态页
        // 增加后窗口只是滑动、点数不增。放开到实际页数（面板宽度决定上限 12）。
        let max_slots = if shortcuts { (PAGE_NAMES.len() + self.status_pages.len()).min(12) } else { 40 };
        let current = all_pages.iter().position(|&page|page==self.page).unwrap_or_default();
        let start = current.saturating_sub(max_slots/2).min(all_pages.len().saturating_sub(max_slots));
        let pages = &all_pages[start..(start+max_slots).min(all_pages.len())];
        let dots_width: f32 = pages.iter().copied().map(dot_w).sum::<f32>() * dot_scale
            + gap * pages.len().saturating_sub(1) as f32;
        // 12 个快捷页时收紧槽宽与分隔间距（对齐上游），否则整行比面板还宽：
        // 左下角音乐图标会被圆角切掉、右侧分页圆点也会溢出面板。
        let shortcut_slot = if pages.len() >= 12 { 25.0 } else { 26.0 };
        let group_gap = if pages.len() >= 12 { 10.0 } else { 14.0 };
        let shortcut_width = if shortcuts { shortcut_slot * pages.len() as f32 + group_gap } else { 0.0 };
        let mut x = (PW - dots_width - shortcut_width) / 2.0;
        let mut clicked = None;
        if shortcuts {
            let row = c.clipped(x - 2.0, dot_y - 11.0, dots_width + shortcut_width + 4.0, 22.0);
            for &page in pages {
                let center = x + shortcut_slot / 2.0;
                let button = row.hit(x, dot_y - 11.0, shortcut_slot, 22.0, ("page-shortcut", page))
                    .on_hover_text(self.navigation_page_name(page))
                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                let (hover, _) = row.hover_t(&button);
                let (ink, bg) = if page == self.page {
                    let accent = self.active_page_shortcut_colors()
                        .and_then(|colors| PAGE_SHORTCUT_KEYS.get(page).and_then(|key| colors.get(*key)))
                        .map_or(theme::GRAY, |&[r, g, b]| Color32::from_rgb(r, g, b));
                    (paint::mix(accent, theme::WHITE, 0.45), paint::alpha(accent, 0.30))
                } else {
                    (paint::mix(Color32::from_gray(174), theme::WHITE, hover),
                     Color32::from_white_alpha((hover * 25.0) as u8))
                };
                // 快捷行不做按压缩放：用户确认缩放会带来局部错位，保持稳定优先。
                let icon = row.scaled(center, dot_y, 1.0);
                icon.fill(center - 10.5, dot_y - 9.0, 21.0, 18.0, 5.0, bg);
                let mut use_default = true;
                #[cfg(feature="sdk-js")]
                if page < PAGE_NAMES.len() {
                    // 内置快捷图标也统一预栅格化，避免天气/日程这类多图元图标
                    // 在动画中各自的像素对齐不一致而抖动。
                    crate::plugin_canvas_ui::draw_shortcut_icon(
                        &icon.painter,
                        icon.rect_unsnapped(center - 9.0, dot_y - 9.0, 18.0, 18.0),
                        page,
                        ink,
                    );
                    use_default = false;
                } else if let Some((id, _)) = self.status_pages.get(page - PAGE_NAMES.len()) {
                    if id == "daozai.days" {
                        // 矢量图标的 area 不能 snap：长按缩放时 s 连续变化，
                        // rect() 会把 18×18 跳到 17/16px，图标中心和描边跟着抖。
                        paint::days_calendar_icon(&icon.painter, icon.rect_unsnapped(center - 9.0, dot_y - 9.0, 18.0, 18.0), ink);
                        use_default = false;
                    } else if let Some(custom) = self.plugins.navigation_icon(id) {
                        crate::plugin_canvas_ui::draw_navigation_icon(
                            &icon.painter, icon.rect_unsnapped(center - 9.0, dot_y - 9.0, 18.0, 18.0),
                            custom.commands(), ink, custom.cache_key(),
                        );
                        use_default = false;
                    }
                }
                if use_default {
                    icon.seg((center - 5.0, dot_y + 4.0), (center - 5.0, dot_y + 1.0), 1.7, ink);
                    icon.seg((center, dot_y + 4.0), (center, dot_y - 4.0), 1.7, ink);
                    icon.seg((center + 5.0, dot_y + 4.0), (center + 5.0, dot_y - 1.0), 1.7, ink);
                }
                if button.clicked() { clicked = Some(page); }
                x += shortcut_slot;
            }
            row.seg((x + group_gap / 2.0, dot_y - 6.0), (x + group_gap / 2.0, dot_y + 6.0), 1.0, Color32::from_gray(55));
            x += group_gap;
        }
        for &i in pages {
            // [daozai-custom] 对齐上游：页码豆一律画普通点，不用插件导航图标替代。
            // 定制版原来在非快捷行模式下把插件页画成 16px 图标，但 x 仍按 4px 点距
            // 前进，图标互相重叠成一团；上游只在快捷行里画插件图标。
            let w = dot_w(i).max(3.0) * dot_scale;
            let on = anim::remap(w, 4.0 * dot_scale, 16.0 * dot_scale);
            let col = paint::mix(Color32::from_rgb(92, 92, 96), theme::WHITE, on);
            c.fill(x, dot_y - dot_size / 2.0, w, dot_size, dot_size / 2.0, col);
            let extra = gap / 2.0;
            let hr = c.hit(x - extra, dot_y - 6.0, w + gap, 12.0, ("dot", i));
            hr.clone().on_hover_text(self.navigation_page_name(i));
            if hr.hovered() && i != self.page {
                c.fill(x - 1.0, dot_y - dot_size / 2.0 - 1.0, w + 2.0, dot_size + 2.0, 3.0, Color32::from_white_alpha(28));
            }
            if hr.clicked() { clicked = Some(i); }
            x += w + gap;
        }
        if let Some(i) = clicked {
            let position=|page|self.settings.page_order.iter().position(|p|*p==page).unwrap_or(usize::MAX);
            let dir = if position(i) > position(self.page) { 1.0 } else { -1.0 };
            self.go(i, dir);
        }
    }

    fn tick(&mut self, env: &Env, dt: f32, elapsed: f32) {
        #[cfg(windows)] crate::smtc::netease_control::boot_scan_shortcuts(self.settings.netease_cdp_control);
        // AI Agent 审批：设置开关同步到 HTTP 服务；关掉时立刻把等待中的请求交还终端。
        #[cfg(windows)] {
            let enabled=self.settings.agent_hooks_enabled;
            if crate::agent_approval::service().is_none() && enabled {
                let _=crate::agent_approval::start();
            }
            if let Some(s)=crate::agent_approval::service(){
                if s.enabled()!=enabled {
                    s.set_enabled(enabled);
                    if !enabled {crate::agent_approval::hand_back_all();}
                }
                // 新审批请求：直接在岛内展开审批面板，不再弹提醒卡片。
                let pending=s.pending();
                if pending.is_empty() && self.approval_open { self.approval_open=false; }
                if self.agent_alerted.len()>1000 {self.agent_alerted.clear();}
                for req in pending {
                    if self.agent_alerted.insert(req.id) {
                        self.approval_open=true;
                        self.expand_page();
                        self.forced_open_until=self.t+30.0;
                    }
                }
            }
        }
        if self.toast.as_ref().is_some_and(|(_,at)|self.t-at>TOAST_SECS as f64){self.toast=None;}
        // 跳转后先用本地目标位置显示；播放器回报追上了、换歌了或超时就交还真实位置。
        let seek_done=self.music_seek_ui.as_ref().is_some_and(|(target,title)|{
            (self.player.now.duration>0.0 && (self.player.now.position-*target).abs()<1.5)
                || self.t>=self.music_seek_quiet_until || &self.player.now.title!=title
        });
        if seek_done {self.music_seek_ui=None;}
        if self.music_restart_at.is_some_and(|at|self.t>=at+1.5){self.music_restart_at=None;}
        if env.today != self.today {
            self.today = env.today.clone();
            self.water = model::Water::load(&env.today);
            self.last_drink=None;
            self.water_ml = self.water.drunk_ml as f32;
            self.water_ring.snap(self.water.percent() / 100.0);
        }
        #[cfg(feature="sdk-js")]
        let mut focus_finished=None;
        if !self.module_on(FOCUS_PAGE) {self.pomo.running=false;self.pomo.completion_pending=false;}
        // 只统计真正在跑的专注阶段：暂停不计，攒满一分钟落盘一次。
        if self.pomo.running && self.pomo.phase==Phase::Focus {
            self.focus_pending += elapsed as f32;
            if self.focus_pending>=60.0 {
                let minutes=(self.focus_pending/60.0).floor();
                self.focus_pending-=minutes*60.0;
                crate::extras::focus_add(minutes as u32);
                let (today,streak)=crate::extras::focus_summary();
                self.focus_today_min=today;
                self.focus_streak_days=streak;
            }
        }
       if self.pomo.running {
            self.pomo.remaining -= elapsed;
            if self.pomo.remaining <= 0.0 {
                let next = match self.pomo.phase {
                    Phase::Focus => {
                        #[cfg(feature="sdk-js")]
                        {focus_finished=Some(self.settings.focus_minutes);}
                        self.pet.react(PetState::Happy);
                        Phase::Rest
                    }
                    Phase::Rest => Phase::Focus,
                };
                self.pomo.phase = next;
                self.pomo.remaining = self.phase_secs(next);
                self.pomo.running = false;
                self.pomo.completion_pending = self.settings.notifications;
                let reminder = match next {
                    Phase::Focus => crate::t!("app.time_to_focus"),
                    Phase::Rest => crate::t!("app.time_for_a_break"),
                };
                self.alert("专注计时", reminder, 1, true);
            }
        }
        self.ring_shown.target = (self.pomo.remaining / self.phase_secs(self.pomo.phase)).clamp(0.0, 1.0);
        self.ring_shown.step(dt);
        self.reset_spin.step(dt);
        self.todo_pop.step(dt);

        // 关闭提醒时清掉待处理状态，避免静音期间提前消耗到点提醒；保留计时，恢复后能正常触发。
        if !self.settings.notifications && self.health_pending.iter().any(|pending| *pending) {
            self.health_pending = [false, false];
            crate::model::save_health_pending(self.health_pending);
            self.alerts.retain(|a| a.health().is_none());
            if self.notice.as_ref().is_some_and(|a| a.health().is_some()) { self.notice = None; }
        }
        let health_reminders_active = self.settings.notifications && self.module_on(WATER_PAGE) && self.remind_window(env);
        if health_reminders_active && self.water.remind && !self.health_pending[HealthReminder::Water as usize] && self.water.percent() < 100.0 && self.t - self.last_reminder >= self.settings.water_minutes as f64 * 60.0 {
            self.alert("喝水时间到了", crate::t!("app.take_a_break_and_drink_ml_of_water", arg0 = self.settings.serving_ml), 2, true);
        }
        // 专注阶段不打断，等专注结束（通常正好进入休息）再提醒。
        let focusing = self.pomo.running && self.pomo.phase == Phase::Focus;
        if health_reminders_active && self.settings.sit_remind && !self.health_pending[HealthReminder::Sit as usize] && !focusing && self.t >= self.sit_due() {
            self.alert(SIT_TITLE, crate::t!("app.get_up_and_take_a_short_walk"), 2, true);
        }
        let now = format!("{} {}", env.today, env.clock.get(..5).unwrap_or("00:00"));
        let todo_on=self.module_on(TODO_PAGE);
        let due: Vec<_> = self.todos.items.iter().enumerate().filter(|(_, item)| todo_on && item.reminder_due(&now)).map(|(i,item)| (i,item.text.clone())).collect();
        for (i,text) in due { self.todos.items[i].mark_reminded(&now); self.todos.save(); self.alert("待办到时间了", text, 4, true); }
        // v0.5.5 会议提醒：.ics 里的开始时间，默认提前 15 分钟（可设 5/15/30）。
        // v0.5.6 起日历（CalDAV）事件走同一套：同一场会（UID + DTSTART）只提醒一次，
        // 邮件和日历两条来源撞上了也只弹一次。
        let lead = self.settings.mail_ics as i64 * 60;
        let now_ts = chrono::Local::now().timestamp();
        let calendar_on = self.module_on(CALENDAR_PAGE);
        let mail_on = self.mail_active();
        // 同一秒且数据源（日程/邮件/忽略/已提醒）都没变时跳过整段遍历；
        // 任一变化 signature 立即改变 → 马上重扫，保留「加日程就提醒」的语义。
        let scan_changed = self.meeting.meeting_scan_sig != Some((now_ts, self.meeting_scan_data_hash(calendar_on, mail_on)));
        if scan_changed {
        let mut picks = Vec::new();
        let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
        // 会议提醒点开后进入日程页；日程模块关闭时不再提醒（含邮件邀请）。
        for entry in self.calendar.local.iter().filter(|_|calendar_on) {
            let Some(at)=entry.reminder_at() else{continue;};
            let key=calendar::dedupe_key(&entry.event);
            let cutoff=if entry.event.all_day{at+60}else{entry.event.start+60};
            if now_ts>=at && now_ts<cutoff && !self.mail.fired.contains(&key) && seen.insert(key.clone()) {
                picks.push((key,entry.event.clone(),"本机日程".into(),CALENDAR_PAGE));
            }
        }
        for (m,provider) in self.calendar_work_events(None).into_iter().filter(|_|calendar_on) {
            let left = m.start - now_ts;
            let key = calendar::dedupe_key(m);
            if !m.all_day && left <= lead && left > -60 && !self.mail.fired.contains(&key) && seen.insert(key.clone()) {
                let source=provider.map(calendar::Provider::chinese_label).unwrap_or("日历");
                picks.push((key, m.clone(), source.to_string(), CALENDAR_PAGE));
            }
        }
        if calendar_on && mail_on {
            for m in self.mail.recent.iter().filter_map(|m| m.meeting.as_ref()).filter(|m|!self.mail_event_ignored(m)) {
                let left = m.start - now_ts;
                let key = calendar::dedupe_key(m);
                if !m.all_day && left <= lead && left > -60 && !self.mail.fired.contains(&key) && seen.insert(key.clone()) {
                    picks.push((key, m.clone(), "邮件邀请".to_string(), CALENDAR_PAGE));
                }
            }
        }
        for (key, meeting, source, page) in picks {
            self.mail.fired.insert(key);
            self.meeting_alert(meeting, source, page);
        }
        // 用扫描后的状态（含本次新增的 fired）更新签名，避免下一帧因 fired 变化重复扫描。
        self.meeting.meeting_scan_sig = Some((now_ts, self.meeting_scan_data_hash(calendar_on, mail_on)));
        }
        self.water_ring.target = self.water.percent() / 100.0;
        self.water_ring.step(dt);
        self.water_ml = anim::approach(self.water_ml, self.water.drunk_ml as f32, 9.0, dt);
        self.water_view_t.target = self.water_view as f32;
        self.water_view_t.step(dt);
        self.sit_view_t.target = if self.sit_mode { 1.0 } else { 0.0 };
        self.sit_view_t.step(dt);
        self.remind_t.target = if self.water.remind { 1.0 } else { 0.0 };
        self.remind_t.step(dt);
        self.sit_t.target = if self.settings.sit_remind { 1.0 } else { 0.0 };
        self.sit_t.step(dt);
        // 剪贴板记录开关：关闭时同时清掉未固定的记录。
        if self.clipboard.is_enabled() != self.clipboard_active() {
            self.clipboard.set_enabled(self.clipboard_active());
        }
        self.shelf_scroll.target = self.shelf_first as f32;
        self.shelf_scroll.step(dt);
        if let Some(at) = self.confirm_clear {
            if self.t - at > 3.0 {
                self.confirm_clear = None;
            }
        }
        // JS 脚本插件：每帧驱动定时器/事件，把脚本通知送上岛。
        #[cfg(feature="sdk-js")]
        {
            let todo_on=self.module_on(TODO_PAGE);
            let quota_on=self.quota_active();
            self.plugins.tick_features_with_visible_status(todo_on,calendar_on,quota_on,&env.today,|_| false);
            if let Some(succeeded)=self.plugins.take_pinned_action_result() {
                self.say(if succeeded { crate::t!("local_ui.action_complete") } else { crate::t!("local_ui.action_failed") });
                self.toast_below=true;
            }
            if let Some(minutes)=focus_finished {
                self.plugins.focus_finished(chrono::Utc::now().timestamp(),minutes,todo_on,calendar_on,quota_on);
            }
            #[cfg(windows)]
            for notice in self.plugins.take_script_notices(self.settings.notifications,chrono::Utc::now().timestamp_millis()) {
                self.receive_plugin_notice(notice);
            }
            self.sync_status_pages();
        }
    }

}

#[cfg(test)]
mod lyric_scroll_tests {
    use super::*;

    #[test]
    fn scroll_waits_at_both_ends(){
        // 句首停留 1 秒：这段时间必须纹丝不动，否则开头一闪而过。
        assert_eq!(lyric_scroll_offset(0.0,30.0,100.0),0.0);
        assert_eq!(lyric_scroll_offset(1.0,30.0,100.0),0.0);
        assert!((lyric_scroll_offset(2.0,30.0,100.0)-30.0).abs()<0.01);
        // 到尾部就停住，不会滚出空白。
        assert_eq!(lyric_scroll_offset(60.0,30.0,100.0),100.0);
    }

    #[test]
    fn lyric_lane_leaves_no_gap_when_pet_is_off(){
        // 关宠物：封面后缘直接接歌词，不能留 48px 的宠物空位。
        let (pet_on_center, pet_on_left)=lyric_lane_geometry(1,true);
        let (_, pet_off_left)=lyric_lane_geometry(1,false);
        assert_eq!(pet_on_center, 36.0+20.0+LANE_PET_HALF+LANE_ART_GAP);
        assert_eq!(pet_on_left, pet_on_center+LANE_PET_HALF+LANE_TEXT_GAP);
        assert_eq!(pet_off_left, 36.0+20.0+LANE_TEXT_GAP);
        assert!((pet_on_left-pet_off_left).abs() > 40.0, "关宠物应收回约 52px 空位");
        // 无电量环时基准是 32。
        let (_, no_ring_off)=lyric_lane_geometry(0,false);
        assert_eq!(no_ring_off, 32.0+LANE_TEXT_GAP);
    }

    #[test]
    fn lyric_text_centers_on_island_midline(){
        // 岛宽 320，中心相对左缘 = 160；文字宽 120 → 左沿 100，中心正好 160。
        let (text_left,lane_right,text_w,center)=(60.0,280.0,120.0,160.0);
        assert_eq!(lyric_centered_left(center,text_left,lane_right,text_w),100.0,
            "短歌词中心必须落在岛体中线，不能像旧代码那样整体右移");
        // 短文字（如「间奏」）同样居中：宽 24 → 左沿 148，中心 160。
        assert_eq!(lyric_centered_left(160.0,60.0,280.0,24.0),148.0);
        // 岛体很窄/文字很长时夹在通道内，不越界。
        assert_eq!(lyric_centered_left(80.0,60.0,280.0,120.0),60.0);
        assert_eq!(lyric_centered_left(300.0,60.0,280.0,120.0),160.0);
    }

    #[test]
    fn speed_fits_line_window_but_stays_readable(){
        // 窗口足够长：按「整句滚完」算，落在可读区间。
        let normal=lyric_scroll_speed(200.0,10.0);
        assert!((normal-25.0).abs()<0.01,"{}",normal);
        // 句子很短、放不下时也不能快到看不清。
        assert_eq!(lyric_scroll_speed(300.0,1.0),SCROLL_MAX_SPEED);
        // 句子很长时不会慢到几乎不动。
        assert_eq!(lyric_scroll_speed(1.0,600.0),SCROLL_MIN_SPEED);
    }

    /// 量化缓存省下的重排开销：`cargo test --lib -- --ignored --nocapture bench_long_line`
    #[test]
    #[ignore]
    fn bench_long_line_layout_cost(){
        let ctx=egui::Context::default();
        let _=ctx.run_ui(Default::default(), |_| {});
        let text="这一句歌词故意写得非常非常长用来测试横向滚动到底能不能把整句话完整地显示出来".to_owned();
        let job=|size:f32|{
            let mut job=egui::text::LayoutJob::simple(text.clone(),egui::FontId::proportional(size),theme::WHITE,186.0);
            job.wrap.break_anywhere=true;
            job
        };
        let n=300;
        let t=std::time::Instant::now();
        for _ in 0..n {let _=ctx.fonts_mut(|fonts|fonts.layout_job(job(11.0)));}
        let one=t.elapsed().as_secs_f64()/n as f64;
        let t=std::time::Instant::now();
        for _ in 0..n {
            for size in [11.0,10.5,10.0,9.5,9.0,8.5,8.0] {let _=ctx.fonts_mut(|fonts|fonts.layout_job(job(size)));}
        }
        let seven=t.elapsed().as_secs_f64()/n as f64;
        // 每句都不一样才会真的走排版，用来区分「命中 egui 内部 galley 缓存」和「真重排」。
        let t=std::time::Instant::now();
        for i in 0..n {
            let mut job=egui::text::LayoutJob::simple(format!("{}{}",text,i),egui::FontId::proportional(11.0),theme::WHITE,186.0);
            job.wrap.break_anywhere=true;
            let _=ctx.fonts_mut(|fonts|fonts.layout_job(job));
        }
        let cold=t.elapsed().as_secs_f64()/n as f64;
        println!("命中缓存 {:.1}us | 未命中(真排版) {:.1}us | 每帧7次 {:.1}us | 30fps 每秒多花 {:.3}ms",
            one*1e6,cold*1e6,seven*1e6,(seven-one)*30.0*1000.0);
    }

    #[test]
    fn cache_matches_only_same_line_and_width(){
        let ctx=egui::Context::default();
        // 字体要等第一次 run 之后才可用。
        let _=ctx.run_ui(Default::default(), |_| {});
        // semibold 字体族由 App 启动时注册，这里只验证匹配逻辑，用默认族即可。
        let job=egui::text::LayoutJob::simple("测试".to_owned(),egui::FontId::proportional(11.0),theme::WHITE,f32::INFINITY);
        let galley=ctx.fonts_mut(|fonts|fonts.layout_job(job));
        let cache=LyricLayoutCache{text:"测试".into(),width:160.0,white:true,title:false,galley,overflow:0.0};
        assert!(cache.matches("测试",160.0,true,false));
        // 换句、改宽度、换颜色、歌名/歌词切换都必须重排。
        assert!(!cache.matches("另一句",160.0,true,false));
        assert!(!cache.matches("测试",200.0,true,false));
        assert!(!cache.matches("测试",160.0,false,false));
        assert!(!cache.matches("测试",160.0,true,true));
    }
}

#[cfg(test)]
mod hover_delay_tests {
    use super::*;
    use crate::anim::Spring;

    fn approx(a: f64, b: f64) { assert!((a - b).abs() < 1e-9, "{a} != {b}"); }

    #[test]
    fn delay_fallback_default_and_minimal_double() {
        approx(hover_delay_secs(200, false), 0.20);
        approx(hover_delay_secs(200, true), 0.40);
        approx(hover_delay_secs(0, false), 0.0);
        approx(hover_delay_secs(0, true), 0.0);
        approx(hover_delay_secs(80, false), 0.08);
        assert!(hover_delay_secs(500, true) <= 1.0, "极简加倍也要有上限");
        assert_eq!(crate::model::Settings::default().hover_delay_ms, 200);
        assert!(200 >= SWELL_MIN_MS && 80 < SWELL_MIN_MS, "默认有预放大、短延时保持静止");
    }

    #[test]
    fn short_delay_filters_mouse_pass_and_expands_earlier() {
        let (bw, full) = (143.0f32, 419.0f32);
        let tuning = crate::model::OpenAnim::Elastic.tuning().unwrap();
        // 80 ms ≈ 5 帧 @60fps：等待期间保持静止，到点才换展开弹簧。
        let mut short = Spring::new(bw, CLOSE.0, CLOSE.1);
        short.target = bw;
        // 200 ms ≈ 12 帧：等待期间跑 SWELL 预放大。
        let mut long = Spring::new(bw, SWELL_K.0, SWELL_K.1);
        long.target = bw * SWELL.0;
        let mut width_before_delay = bw;
        for frame in 0..10 {
            if frame == 5 {
                short.tune(tuning.open_w.0, tuning.open_w.1);
                short.target = full;
            }
            short.step(1.0 / 60.0);
            long.step(1.0 / 60.0);
            if frame == 3 { width_before_delay = short.pos; }
        }
        assert!((width_before_delay - bw).abs() < 0.01,
            "延时内不该有任何形变，划过 <80 ms 就不会展开：{width_before_delay}");
        assert!(short.pos > long.pos + 20.0,
            "短延时应更早进入展开：{} vs {}", short.pos, long.pos);
    }

    #[test]
    fn zero_delay_arrives_earlier_than_default() {
        let (bw, full) = (143.0f32, 419.0f32);
        let near = bw + (full - bw) * 0.9;
        let tuning = crate::model::OpenAnim::Elastic.tuning().unwrap();
        let mut direct = Spring::new(bw, tuning.open_w.0, tuning.open_w.1);
        direct.target = full;
        let mut relay = Spring::new(bw, SWELL_K.0, SWELL_K.1);
        relay.target = bw * SWELL.0;
        let (mut direct_frames, mut relay_frames) = (None, None);
        for frame in 0..600 {
            if frame == 12 {
                relay.tune(tuning.open_w.0, tuning.open_w.1);
                relay.target = full;
            }
            direct.step(1.0 / 60.0);
            relay.step(1.0 / 60.0);
            if direct_frames.is_none() && direct.pos >= near { direct_frames = Some(frame + 1); }
            if relay_frames.is_none() && relay.pos >= near { relay_frames = Some(frame + 1); }
            if direct_frames.is_some() && relay_frames.is_some() { break; }
        }
        let (d, r) = (direct_frames.expect("零延时没到位"), relay_frames.expect("默认延时没到位"));
        assert!(d < r, "零延时应更早到位：{d} 帧 vs {r} 帧");
    }
}
