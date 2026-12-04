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
use crate::smtc::{NowPlaying, Transport};
use crate::theme::{self, size, W};
use eframe::egui::{self, Color32, Pos2, Rect, Vec2};
use std::cell::RefCell;

// 页面元数据统一放在 page_registry；这里再导出，保持既有 `crate::app::*` 调用点不变。
pub use crate::page_registry::{
    BLUETOOTH_PAGE, CALENDAR_PAGE, FOCUS_PAGE, MAIL_PAGE, MUSIC_PAGE, PAGE_NAMES, PAGE_SETTINGS_TABS,
    QUOTA_PAGE, SHELF_PAGE, TODO_PAGE, WATER_PAGE, WEATHER_PAGE,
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
            color:"blue".into(),click:String::new(),priority,ttl:0.0,icon:String::new(),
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
        let list=[status("dl","下载 · 很长的文件名",3,Some(0.5)), status("agent-x","Codex 运行中 · 短",1,None)];
        // 预算充足：都走胶囊，有进度的也是胶囊（进度画底部条）。
        let (w,rings)=App::status_render_modes(&list,1000.0);
        assert_eq!(rings,vec![false,false]);
        assert!(w[0]>App::STATUS_RING_W);
        // 预算只够一条：低优先级（agent-x）降级为圆环，高优先级保持胶囊。
        let (w,rings)=App::status_render_modes(&list,200.0);
        assert_eq!(rings,vec![false,true]);
        assert_eq!(w[1],App::STATUS_RING_W);
        assert!(w[0]>App::STATUS_RING_W);
    }

    #[test]
    fn maa_uses_capsule_when_room_and_ring_when_tight(){
        let list=[status("maa","MAA · 长任务名",5,None)];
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
/// 且是 paint-time 缩放、不动布局；这里取 4%，且在 6% 文字死区以内，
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

/// v0.5.6：日程（CalDAV）的界面状态。密码只在表单里暂存，保存后立刻清掉。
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
    /// 本次运行实际使用兼容渲染（Direct3D 12）；设置里的开关与它不同时提示重启。
    pub render_compat_running: bool,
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
    page_from_elapsed: f32,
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
    page_dir: f32,
    page_t0: f64,
    /// 邮件页「全部/未读」指示器的滑动弹簧（0=全部，1=未读；Pack-v2 demo 300/0.5）。
    mail_tab: Spring,
    /// 正在渲染翻页过渡里快速淡出的旧页（见 body 的 in_tx 分支）。
    /// 旧页控件一律走矢量玻璃：GPU 透镜没有透明度通道，跟不了 old_a 淡出。
    old_page_render: bool,
    /// 上一帧是否展开，只在「收起 → 展开」沿请求一次立即采样。
    /// 自动主题不再锁快照：GPU 透镜提前放行后，矢量预览与 GPU 读同一个 liquid_k。
    was_open: bool,
    dots: [Spring; 11],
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
    /// 久坐计时起点，确认提醒或点「起身了」后重置。
    pub(crate) sit_start: f64,
    pub(crate) sit_t: Spring,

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
    /// 控件弹簧：入场（跟着 `reveal` 张开，带过冲）与按压（果冻回弹）。
    /// 公式 a = -k(x-target) - 2ζ√k·v，和岛体自己的 w/h 同一套实现。
    pub(crate) ctl_appear:[anim::Spring; CTL_N],
    pub(crate) ctl_press:[anim::Spring; CTL_N],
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
    pub listener_status: String,
    pub(crate) notice: Option<Alert>,
    pub(crate) hud_notice: Option<Alert>,
    hud_alpha: f32,
    notice_width: Spring,
    notice_details: bool,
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

impl App {
    /// 取出 frame() 之后由设置页等推迟入队的命令，交给外壳当帧执行。
    pub fn take_deferred_cmds(&mut self)->Vec<Cmd>{std::mem::take(&mut self.pending)}
    /// 未当场消费的命令放回队列，下一帧照常处理。
    pub fn requeue_cmds(&mut self,cmds:Vec<Cmd>){self.pending.extend(cmds);}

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
            render_compat_running: settings.render_compat,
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
            page_from_elapsed: PAGE_TURN_DURATION,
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
            page_dir: 1.0,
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
            sit_start: 0.0,
            sit_t: Spring::new(1.0, 400.0, 0.8),
            pomo: Pomo { phase: Phase::Focus, remaining: focus_seconds, running: false }, settings_editing:false,
            ring_shown: Spring::new(1.0, 160.0, 0.95),
            reset_spin: Spring::new(0.0, 160.0, 0.82),
            adding: false,
            todo_input_focused: false,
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
            ctl_appear:std::array::from_fn(|_|anim::Spring::new(0.0,CTL_APPEAR.0,CTL_APPEAR.1)),
            ctl_press:std::array::from_fn(|_|anim::Spring::new(0.0,CTL_PRESS.0,CTL_PRESS.1)),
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
           calendar: CalendarState::load(),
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

    pub fn say(&mut self, msg: impl Into<String>) {
        self.toast = Some((msg.into(), self.t));
        self.toast_below = false;
        self.toast_align = true;
    }

    pub fn messenger_unavailable(&mut self, message: impl Into<String>) {
        self.say(message);
        self.toast_below = true;
    }

    /// v0.5.4：把系统音量与蓝牙设备状态同步进界面；只在连接/断开时提示一次。
    fn sync_device(&mut self, env: &Env) {
        // 与上游 v0.6.70 对齐：设备列表必须先同步，且不受"连接提示开关"影响。
        // 2.4G 接收器由 Env.receivers 提供；漏掉这段时设备实际连着，页上却显示未连接。
        if !(self.open && self.page == BLUETOOTH_PAGE) { self.wireless_enter_at = None; }
        self.track_wireless_changes(&env.bt);
        self.wireless_devices = env.bt.clone();
        if self.module_on(BLUETOOTH_PAGE) {
            self.wireless_devices.extend(env.receivers.iter().cloned());
        }
        if self.wireless_focus.as_ref().is_some_and(|id| !self.wireless_devices.iter().any(|d| &d.id == id)) {
            self.wireless_focus = None;
        }
        if self.t >= self.volume_quiet_until {
            if let Some(v) = env.volume {
                self.volume_ui = Some(v);
            }
        }
        let battery_enabled = self.settings.bluetooth_battery_notifications && self.module_on(BLUETOOTH_PAGE);
        let connection_enabled = self.settings.bluetooth_notifications;
        if !battery_enabled || !connection_enabled {
            let enabled = |a: &crate::extras::Alert| {
                a.source != crate::extras::AlertSource::Internal || a.title != "蓝牙设备"
                    || if a.page == BLUETOOTH_PAGE { battery_enabled } else { connection_enabled }
            };
            self.alerts.retain(&enabled);
            if self.notice.as_ref().is_some_and(|a| !enabled(a)) { self.notice = None; }
        }
        if !connection_enabled {
            self.bt_shown.clear();
            self.bt_initialized=false;
            return;
        }
        if !env.bt_ready { return; }
        // 只把首次完整扫描作为基线，之后的连接变化都应提示。
        if !self.bt_initialized {
            self.bt_initialized = true;
            self.bt_shown = env.bt.iter().filter(|d| d.connected).cloned().collect();
            return;
        }
        let connected: Vec<_> = env.bt.iter()
            .filter(|d| d.connected && !self.bt_shown.iter().any(|old| old.id == d.id))
            .cloned().collect();
        let disconnected: Vec<_> = self.bt_shown.iter()
            .filter(|d| !env.bt.iter().any(|new| new.connected && new.id == d.id))
            .cloned().collect();
        for device in &connected { self.bluetooth_alert(device, true); }
        for device in &disconnected { self.bluetooth_alert(device, false); }
        self.bt_shown = env.bt.iter().filter(|d| d.connected).cloned().collect();
    }

    /// 距离上次交互的秒数（小精灵出现的依据）。
    pub fn idle_for(&self) -> f64 {
        self.system_idle.unwrap_or(self.t - self.last_input)
    }

    #[cfg(windows)]
    pub fn wireless_compat_store(&self) -> crate::bt::compat::Store {
        #[cfg(feature="sdk-js")]
        let store = self.plugins.wireless_store();
        #[cfg(not(feature="sdk-js"))]
        let store = crate::bt::compat::Store::default();
        store.with_component(self.wireless_enhancement.clone())
    }

    /// 当前激活的 D3D11 材质包（方案 B；不依赖已退役的 sdk-material/wgpu 栈）。
    #[cfg(all(windows, feature="sdk-js"))]
    pub fn material_spec(&self) -> Option<crate::local_plugins::MaterialSpec<'_>> {
        self.plugins.active_material()
    }

    /// 取消材质包激活，回退到内置液态玻璃 pass。
    #[cfg(all(windows, feature="sdk-js"))]
    pub fn deactivate_material(&mut self) -> Result<(), String> {
        self.plugins
            .activate_material(None, false)
            .map_err(|error| error.to_string())
    }

    // ---------- 功能模块：页面开关即模块开关，关闭后页面隐藏、后台同步和提醒一并停止 ----------

    /// 模块是否开启（与「页面管理」里的页面开关一致）。
    pub fn module_on(&self,page:usize)->bool {
        self.settings.visible_pages.get(page).copied().unwrap_or_else(||page-PAGE_NAMES.len()<self.status_page_count())
    }
    /// 旧版设置页里「新邮件提醒」「开启 AI 额度」与页面管理的模块开关是两层开关。
    /// 合并后只保留模块开关：旧的内部开关关着时，迁移为模块关闭，内部开关恢复为开。
    /// 只剩这一个页面、模块关不掉时保持原样，不改变已有行为。
    pub fn migrate_merged_switches(&mut self){
        let mut settings_changed=false;
        if !self.settings.mail_enabled {
            self.set_page_visible(MAIL_PAGE,false);
            if !self.settings.visible_pages[MAIL_PAGE] {self.settings.mail_enabled=true;settings_changed=true;}
        }
        if !self.quota.config.enabled {
            self.set_page_visible(QUOTA_PAGE,false);
            if !self.settings.visible_pages[QUOTA_PAGE] {self.quota.config.enabled=true;self.quota.config.save();settings_changed=true;}
        }
        if settings_changed {self.settings.save();}
    }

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

    /// 插件常驻胶囊点击：根据声明打开临时查看页或执行快捷动作。
    #[cfg(feature="sdk-js")]
    pub(crate) fn click_pinned(&mut self, ctx: &egui::Context, id: &str, primary: crate::sdk_spike::local::PinnedPrimary) {
        use crate::sdk_spike::local::PinnedActionResult;
        self.sync_status_pages();
        let Some(index)=self.status_pages.iter().position(|(source,_)|source==id) else {return;};
        let page=PAGE_NAMES.len()+index;
        match primary {
            crate::sdk_spike::local::PinnedPrimary::Page => { self.show_page(page); return; }
            crate::sdk_spike::local::PinnedPrimary::View { view, item } => {
                if !self.plugins.open_pinned_entry(id, &view, item.as_deref()) {return;}
            }
            crate::sdk_spike::local::PinnedPrimary::Action { action, label } => {
                let feedback=match self.plugins.submit_pinned_action(ctx,id,&action,&label) {
                    PinnedActionResult::Copied => Some(crate::t!("app.copied")),
                    PinnedActionResult::Opened => Some(crate::t!("app.link_opened")),
                    PinnedActionResult::Queued => Some(crate::t!("app.running")),
                    PinnedActionResult::Unavailable => Some(crate::t!("app.action_unavailable")),
                    PinnedActionResult::NeedsPage => None,
                };
                if let Some(message)=feedback {
                    self.say(message);
                    self.toast_below=true;
                    return;
                }
            }
        }
        self.pinned_return_page.get_or_insert(self.page);
        self.turn_to_page(page,1.0);
        self.hover_lock=false;
        self.forced_open_until=0.0;
        self.expand_page();
    }

    /// 上游插件画布用的岛体主题色；对接本地皮肤实现。
    #[cfg(feature="sdk-js")]
    pub(crate) fn island_palette(&self)->Option<crate::skin_paint::Palette> { self.skin_palette() }
    #[cfg(feature="sdk-js")]
    pub(crate) fn island_overlay_fill(&self)->Color32 { self.preview_fill() }
    /// 常驻内容缩放：有插件停靠内容或歌词时不压缩，保证内容完整可读。
    fn resident_fit(&self)->f32 {
        #[cfg(feature="sdk-js")]
        if !self.pinned_displays.is_empty() { return 1.0; }
        if self.island_lyrics_active() { return 1.0; }
        (self.resident_limit()/self.resident.target.width).min(1.0)*self.resident_squeeze()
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

    /// 慢帧日志用：当前页与展开状态。
    pub fn debug_state(&self) -> (usize, bool) {
        (self.page, self.open)
    }

    pub fn is_editing(&self) -> bool {
        // 注意：剪贴板搜索框**不算**「正在输入」的保持展开条件。它只是面板上的
        // 一个浮层，用户移出鼠标就该跟岛体一起收起；否则搜索框一直把 want 钉成 true，
        // 岛体永远不收。真正需要防误收的是待办/日历/任务这类模态编辑。
        self.adding || self.editing.is_some() || self.todo_choosing || self.task_dialog.is_some() || self.calendar.draft.is_some() || self.settings_editing
    }

    pub fn foreground_changed(&mut self) {
        if self.todo_ime_frame {return;}
        self.hover_lock=true;
        if self.adding && self.buf.trim().is_empty(){self.cancel_edit();}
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

    fn dots_target(&mut self) {
        for (i, d) in self.dots.iter_mut().enumerate() {
            d.target = if i == self.page { 16.0 } else { 4.0 };
        }
        #[cfg(feature="sdk-js")]
        {
            // 状态页数量变化时同步弹簧数量，避免 nav() 越界。
            if self.status_dots.len()!=self.status_pages.len() {
                self.status_dots=(0..self.status_pages.len())
                    .map(|i|Spring::new(if PAGE_NAMES.len()+i==self.page {16.0}else{4.0},380.0,0.86)).collect();
            }
            for (i,d) in self.status_dots.iter_mut().enumerate() {
                d.target=if PAGE_NAMES.len()+i==self.page {16.0}else{4.0};
            }
        }
    }

    pub(crate) fn cancel_edit(&mut self) {
        self.settings_editing=false;
        self.adding = false;
        self.editing = None;
        self.todo_choosing = false;
        self.task_dialog=None;
        self.calendar.draft=None;
        // 剪贴板搜索浮层随关闭一起收起：清空关键词和焦点，液态水滴回缩。
        self.clip_query.clear();
        self.clip_search_open=false;
        self.clip_search_focus=false;
        self.clip_typing=false;
        if self.liquid_search_state==2 {self.liquid_search_state=3;}
        self.buf.clear();
        self.todo_input_focused=false;
        self.todo_ime_active=false;
        self.todo_ime_frame=false;
    }

    pub(crate) fn effective_minimal(&self)->bool {self.settings.minimal || self.browser_minimal_active}
    /// 下载流程是否活跃：状态总线里有下载聚合条目（id == "dl"）。
    /// 下载中 / 完成 / 取消的提示期间都算活跃，此时岛不避让、保持常驻显示。
    pub(crate) fn download_active(&self)->bool {
        self.status_live.iter().any(|s| (s.id == "dl" || s.id.starts_with("dl-")) && !s.banner_only)
    }
    pub(crate) fn pet_enabled(&self)->bool {self.settings.pet && !self.effective_minimal() && !self.side()}
    pub(crate) fn pet_space(&self)->f32 {if self.pet_enabled(){44.0}else{0.0}}
    pub fn set_pet(&mut self,enabled:bool) {
        self.settings.pet=enabled;if enabled {self.settings.minimal=false;}self.settings.save();
    }
    pub fn set_minimal(&mut self,enabled:bool) {
        self.settings.minimal=enabled;if enabled {self.settings.pet=false;}self.settings.save();
    }
    fn base_size(&self) -> (f32, f32) {
        if !self.compact_notices()&&!self.open {
            if let Some(a)=&self.notice {let (width,height)=self.notice_size(a);return (width+self.pet_space(),height);}
        }
        if self.side() {
            // 左右停靠：竖向胶囊（通知仍是贴边滑出的横向卡片，见上）。
            return self.side_base_size(self.effective_minimal()&&self.notification_bell().is_none());
        }
        if self.island_lyrics_active() {
            (self.lyric_bar_width(),BAR_H)
        } else if self.effective_minimal()&&self.notification_bell().is_none() {
            (BAR_W_MIN, BAR_H_MIN)
        } else {
            (self.resident.target.width.min(self.resident_limit()), BAR_H)
        }
    }

    /// 入口视觉同步：玻璃档位/主题/形变参数、浏览器最小态与截图坐标。
    fn sync_visual_env(&mut self, env: &Env, win: Rect, dt: f32) {
        if self.settings.skin == model::Skin::Liquid {
            // 桌面拓扑检测放在这里（而不是只放在抓屏路径）：切显示模式时岛仔多半
            // 是收起态、根本不抓屏，只在抓屏时检测会整段错过 —— 展开后仍用旧拓扑
            // 的背景，玻璃直接花掉。内部自带 ~100ms 降频，开销可忽略。
            crate::wgc::poll_topology();
            // 液态玻璃的背景来自实时抓屏，有动画/悬停/拖动时要保持高节拍。
            self.glass_tick = crate::core::frame::glass_tick(
                self.settings.skin,
                self.glass_morph,
                self.ctl_down,
                env.cursor.is_some_and(|p| win.contains(p)),
            );
        } else {
            self.glass_tick = 0;
        }
        // 液态玻璃深/浅主题：自动模式按 OKLab 感知亮度判断（0.61/0.73 滞回避免闪），
        // 手动模式直接固定深或浅；WCAG luma 只做极端值兜底：过亮必须深墨字、过暗必须白字。
        // GPU 透镜已在展开期提前放行，矢量预览与 GPU 读同一个 liquid_k，
        // 所以自动主题持续跟随实时采样，不再锁快照——否则会停在收起态的壁纸色。
        let tone=crate::gpu_glass::background_tone();
        let wcag=crate::gpu_glass::background_luma();
        let target=crate::core::frame::liquid_target(
            self.settings.liquid_theme,tone,wcag,self.liquid_k,
        );
        self.liquid_k+=(target-self.liquid_k)*(dt as f32*6.0).clamp(0.0,1.0);
        // 形变强度：用展开进度的变化率驱动，按帧衰减。
        // 展开/折叠只有约 100ms，progress 一帧就到 1，所以不能用 progress 本身
        // 做包络；用速度才能在形变期间持续给出「玻璃被拉动」的增强。
        let prog=self.progress().clamp(0.0,1.0);
        let dp=((prog-self.last_progress)/dt.max(0.001)).abs();
        self.last_progress=prog;
        self.glass_morph=(self.glass_morph*0.74).max((dp*0.30).min(1.0));
        // 形变强度倍数来自设置项，每帧同步给着色器（成本就是一次原子写）。
        crate::gpu_glass::set_morph_scale(self.settings.liquid_morph);
        crate::gpu_glass::set_liquid_optics(self.settings.liquid_refract_px,self.settings.liquid_chroma_px);
        crate::gpu_glass::set_liquid_look(self.settings.liquid_blur_px,self.settings.liquid_band_px,self.settings.liquid_edge_w_px,self.settings.liquid_edge_op);
        #[cfg(windows)]
        crate::d3d11::wgc_capture::set_cursor_capture(self.settings.liquid_cursor_capture);
        // 高光跟随鼠标：迁移到 D3D11 时漏接的线——之前 shader 的 lightcfg.x 恒为 0，
        // 滑杆怎么拖都只出固定左上光。每帧同步，拖滑杆立即生效。
        crate::gpu_glass::set_light_follow(self.settings.liquid_light_mode);
        // 岛体投影开关：投影已移到 HLSL 玻璃 pass 里画，egui 侧不再画。
        crate::gpu_glass::set_shadow(self.settings.liquid_shadow);
        if let Some(at_top)=env.browser_at_top {self.browser_at_top=at_top;}
        self.screen=env.screen;
        self.window_origin=env.window_origin;
        self.cursor_win=env.cursor;
        if self.settings.skin.is_glass() {
            self.glass_tint=crate::core::frame::glass_tint_step(
                self.settings.skin,env.backdrop,env.glass_blur,self.glass_tint,dt,
            );
        }
        // 下载流程（下载中/完成/取消的提示）活跃时不避让，保持常驻显示，
        // 下载流程活跃时保持常驻，否则浏览器全屏时下载进度/结果会被收成细线看不见。
        let browser_minimal=self.settings.browser_minimal && self.browser_at_top && !self.download_active();
        if browser_minimal && !self.browser_minimal_active && !self.hold_open {
            self.open=false;
            self.hover_lock=!self.hold_open;
            self.hover_since=None;
            self.leave_since=None;
            self.hover_open_area=None;
            self.forced_open_until=0.0;
        }
        self.browser_minimal_active=browser_minimal;
    }

    /// MAA 日志轮询：仅在启用时跟随 asst.log / gui.log，否则清空读取器与状态。
    fn poll_maa(&mut self) {
        // MAA 对接：仅在通知名单里开启 MAA 时跟随日志；关掉即停（不读盘）。
        // asst.log 提供一次性事件（公招高星/出错），gui.log 提供任务队列进度（常驻胶囊）。
        if self.maa_enabled() {
            let dir=self.maa_log_path().and_then(|p|p.parent().map(|d|d.to_path_buf()));
            self.maa.watch.follow(dir.as_ref().map(|d|d.join("asst.log")));
            for line in self.maa.watch.poll_lines() {
                if let Some(event)=crate::maa::parse_callback(&line) { self.maa_event(event); }
            }
            self.maa.prog.follow(dir.as_ref().map(|d|d.join("gui.log")));
            for line in self.maa.prog.poll_lines() { self.maa.tracker.feed(&line); }
            self.refresh_maa_status();
        } else {
            self.maa.watch.follow(None);
            self.maa.prog.follow(None);
            self.maa.tracker.reset();
            self.maa.status=None;
        }

    }

    /// Esc 统一处理：音量弹窗、插件表单焦点与编辑态快照恢复。
    fn handle_escape(&mut self, ctx: &egui::Context) {
        if self.music_volume_open && ctx.input_mut(|i|i.consume_key(egui::Modifiers::NONE,egui::Key::Escape)) {
            self.music_volume_open=false;
        }
        #[cfg(feature="sdk-js")]
        if self.plugin_form_focused && true
            && ctx.input_mut(|i|i.consume_key(egui::Modifiers::NONE,egui::Key::Escape))
        {
            ctx.memory_mut(|memory| {
                if let Some(id)=memory.focused() {memory.surrender_focus(id);}
            });
            self.plugin_form_focused=false;
        }
        #[cfg(feature="sdk-js")]
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) && self.is_editing() {
            // egui 0.35 的 DragValue 会把键入值立即写回；这里用聚焦时快照恢复旧语义。
            if self.settings_editing {
                let snapshot_id = egui::Id::unique("settings-edit-snapshot");
                if let Some((field_id, before)) = ctx.data(|data| {
                    data.get_temp::<(egui::Id, crate::model::Settings)>(snapshot_id)
                }) {
                    ctx.data_mut(|data| data.remove::<(egui::Id, crate::model::Settings)>(snapshot_id));
                    // 清掉 DragValue 缓存的编辑文本，否则下一帧又会把键入值写回来。
                    ctx.data_mut(|data| { data.remove_temp::<String>(field_id); });
                    self.settings = before;
                    self.settings.save();
                }
            }
            self.cancel_edit();
        }
    }

    /// 上游 v0.6.70：常驻区比展开面板还宽时（比如开了综合监测），展开、收起途中
    /// 岛宽会先窄于常驻内容；让常驻内容跟着岛宽等比收拢，而不是被岛边缘直接切掉。
    fn resident_squeeze(&self)->f32 {
        if self.side()||self.island_lyrics_active()||self.notice.is_some() {return 1.0;}
        let content=self.resident.target.width.min(self.resident_limit());
        (self.w.pos/content.max(1.0)).clamp(0.5,1.0)
    }

    /// 0 = 药丸，1 = 完整面板（展开时可略超过 1）。
    #[cfg(test)]
    pub(crate) fn current_width(&self) -> f32 { self.w.pos+self.notice_width.pos }

    pub fn progress(&self) -> f32 {
        let (bw, bh) = self.base_size();
        // 左右停靠时面板沿水平方向从边缘滑出，用宽度衡量展开程度。
        if self.side() {return (self.w.pos - bw) / (PW - bw).max(1.0);}
        (self.h.pos - bh) / (self.page_height.pos - bh).max(1.0)
    }

    // ---------------------------------------------------------------
    // 每帧入口
    // ---------------------------------------------------------------
    pub fn frame(&mut self, ui: &mut egui::Ui, win: Rect, env: &Env) -> FrameOut {
        let ctx = ui.ctx().clone();
        #[cfg(feature="sdk-js")]
        {
            self.pet.set_body(self.plugins.appearance_pet_body());
            self.plugins.sync_canvas_fonts(&ctx);
            self.pet.expressions.set_sheets(self.plugins.appearance_pet());
        }
        #[cfg(all(windows, feature="sdk-js"))]
        {
            // 每帧同步激活材质到 D3D11 运行时。源码未变时只更新参数，不会重复编译。
            let applied = if let Some(spec) = self.plugins.active_material() {
                crate::local_plugins::material_d3d11::set_active(
                    Some(spec.id), spec.entry, spec.source, spec.params,
                )
            } else {
                crate::local_plugins::material_d3d11::clear();
                Ok(())
            };
            // 安装时已经校验过；这里失败就回退内置玻璃，不逐帧弹提示打扰用户。
            if let Err(error) = applied {
                crate::wgc::log(&format!("材质包加载失败：{error}"));
            }
        }
        let (dt, elapsed) = crate::core::frame::frame_timing(self.last_t, env.t);
        // 控件弹簧要先于页面绘制更新，读不到 egui 的 response，只能问指针状态。
        self.ctl_down = ctx.input(|i| i.pointer.primary_down());
        self.last_t = Some(env.t);
        self.t = env.t;
        self.fullscreen_hidden=env.fullscreen_hidden;
        // 模态文件对话框（选快捷方式/导入文件）会阻塞 UI 循环，say() 记下的起点
        // 还是阻塞前的帧时间，下一帧时间一跳，提示会被判成过期、一帧都看不到。
        // 这里把起点对齐到 say() 之后的第一帧，仍然只用 Env::t，不读系统时钟。
        if self.toast_align {
            if let Some((_,at))=&mut self.toast {*at=self.t;}
            self.toast_align=false;
        }
        self.quota_tick();
        self.weather_tick();
        self.current_hour=env.hour();
        self.system_idle=env.idle_seconds;
        self.dt = dt;
        // 展开瞬间请求立即采样：收起态往往只有壁纸，展开后必须尽快采到真实背景。
        if self.open && !self.was_open { crate::wgc::request_theme_sample(); }
        self.was_open = self.open;
        self.sync_visual_env(env, win, dt);
        if !self.started {
            self.started = true;
            self.last_input = env.t;
            self.last_reminder = env.t;
            self.sit_start = env.t;
            self.page_t0 = env.t - 10.0;
            if self.page==CALENDAR_PAGE {self.request_calendar_month(false);}
        }
        let mut cmds = Vec::new();

        self.tick(env, dt, elapsed);
        #[cfg(all(windows, feature="sdk-js"))]
        self.tick_codex_live(&ctx, env);
        #[cfg(feature="sdk-js")]
        if self.plugins.watch_files_enabled() { ui.ctx().request_repaint_after(std::time::Duration::from_millis(200)); }
        self.sync_device(env);
        self.update_mail_code_alerts(env);
        self.tick_alerts();
        // 上游 v0.6.70：锁屏/全屏/Esc 时收起插件详情，并按设置隐藏通知正文。
        #[cfg(windows)]
        self.tick_plugin_notices(&ctx, env);
        // 插件通知详情展开时独占岛体，普通常驻/面板内容让位。
        #[cfg(windows)]
        let plugin_notice_detail = self.plugin_notice_detail_open();
        #[cfg(not(windows))]
        let plugin_notice_detail = false;
        self.sync_notice_snapshot(dt);
        self.update_media(env,&ctx);
        let bell=self.notification_bell().is_some()&&!self.compact_notices();
        // 手机电量已迁入「无线设备」页，岛仔常驻不再轮询（避免每帧读手机连接卡片）。
        let phone=(None,false);
        // 本机电量与手机电量彻底分开：电量开关只管本机，手机电量开关只管手机，
        // 两个来源各自判断、各自显示，互不影响。
        self.resident_power=(env.battery,env.charging);
        self.phone_resident=phone;
        if self.settings.phone_battery {self.phone_events(phone.0,phone.1);}
        self.pc_events(env.battery,env.charging);
        // 勿扰到点自动解除；同时把设置项归零，避免界面上还显示着「60 分钟」。
        if self.meeting.quiet_until>0.0 && self.t>=self.meeting.quiet_until {self.meeting.quiet_until=0.0;self.settings.quiet_minutes=0;self.settings.save();}
        if self.t-self.meeting.meeting_checked_at>5.0 {self.meeting.meeting_checked_at=self.t;self.meeting_quiet(env);}
        self.tick_snoozed();
        if self.keyword_src!=self.settings.notice_keywords {
            self.keyword_src=self.settings.notice_keywords.clone();
            self.keywords=self.settings.keywords().iter().map(|word|word.to_lowercase()).collect();
        }
        self.clipboard.flush();
        if self.t-self.quota_checked_at>30.0 {self.quota_checked_at=self.t;self.quota_threshold_alert();}
        let mut layout=Layout::new(self.battery_visible(),self.quota_bar_indices().len(),self.player.now.is_island_media()&&!bell,self.pomo.running,bell,self.pet_enabled(),self.weather_pill().is_some());
        let performance_bar=self.performance_on_bar();
        if performance_bar { layout.add_performance(self.settings.performance_bar.width(self.live_performance_metrics(),&self.settings.performance_metric_order)); }
        // [daozai-custom] 对齐上游 v0.6.74：日期常驻时给时钟槽加宽，放日期组。
        let layout_day=if self.settings.resident_date==model::ResidentDate::Off {None}else{
            chrono::NaiveDate::parse_from_str(&env.today,"%Y-%m-%d").ok()
                .and_then(|today|ResidentDay::new(self.settings.resident_date,today))
        };
        if let Some(day)=layout_day.as_ref() {
            let clk=self.settings.show_clock.then(||self.settings.clock_text(&env.clock));
            layout.set_clock_width(day.group_width(ui.ctx(),clk.as_deref()));
        }else{
            let extra=crate::core::frame::clock_extra_width(
                self.settings.clock_period!=0, self.settings.clock_seconds,
            );
            if extra>0.0 {layout.widen_clock(extra);}
        }
        // 两个电量环并排：电池槽加宽 20px，其余槽位自动让开。
        #[cfg(feature="sdk-js")]
        {
            let suppress = false;
            let (mut displays, repaint) = self.plugins.pinned_displays(self.open || suppress);
            self.pinned_frame = PinnedFrame { repaint_after: repaint, animating: false };
            for display in &mut displays { display.measure_width(ui); }
            self.pinned_horizontal_width=WIN_W;
            if !self.side() {
                let widths:Vec<f32>=displays.iter().map(|d|d.width(156.0)).collect();
                let pinned_width: f32=widths.iter().map(|w|w+12.0).sum();
                if pinned_width>0.0 {
                    self.pinned_horizontal_width=(layout.width+pinned_width+32.0+self.unread_stack_len(true)).max(WIN_W);
                }
                layout.append_pinned(&widths,self.resident_limit());
            }
            self.pinned_displays = displays;
            self.visible_plugin_pins.clear();
        }
        // 上游 v0.6.70：无线设备常驻整组接入；放不下就整组隐藏，不挤压其它常驻项。
        // 必须在 reorder 之前 append：让 BLUETOOTH 槽位先存在，reorder 才能按
        // resident_order 把它排到用户拖动的位置（以前在 reorder 之后 append，
        // 导致设置页拖动了无线设备、岛体上却总被追加到最右）。
        let wireless=self.wireless_resident();
        let wireless_w=self.wireless_bar_width();
        let wireless_fits=!wireless.is_empty() && wireless_w<=self.resident_limit()-layout.width-12.0;
        if wireless_fits { layout.append_bluetooth(wireless_w); }
        if !self.settings.resident_order.is_empty() {
            let order: Vec<_> = self.settings.resident_order.iter().filter_map(|item| match item {
                bar::ResidentItem::Builtin(slot) => Some(*slot),
                #[cfg(feature="sdk-js")]
                bar::ResidentItem::Plugin(id) => layout.pinned_slots().zip(&self.pinned_displays)
                    .find_map(|(slot, display)| (display.plugin == *id).then_some(slot)),
                #[cfg(not(feature="sdk-js"))]
                bar::ResidentItem::Plugin(_) => None,
            }).collect();
            layout.reorder(&order);
        }
        if self.battery_ring_count()==2 {layout.widen_battery(20.0);}
        for (position,extra) in self.quota_balance_layout(&ctx){layout.balance_tail(position,extra);}
        if self.settings.clock_period!=0 { layout.widen_clock(40.0); }
        if self.settings.clock_seconds { layout.widen_clock(24.0); }
        if let Some(extra)=self.weather_pill_extra(&ctx){ layout.widen(bar::WEATHER,extra); }
        if !self.settings.show_clock {layout.hide_clock();}
        // [daozai-custom] 状态总线末位槽：所有上游布局（含 pinned/wireless/reorder/widen）完成后，
        // 状态区只吃剩余空间；不够一个圆环就隐藏。上游布局一行不改，合并时无需处理。
        let status_width=self.status_total_width();
        if status_width>0.0 { layout.add_status(status_width,self.resident_limit()); }
        if self.pet_enabled() {
            if let Some(a)=self.notice.as_ref().filter(|_|!self.compact_notices()&&!self.open){layout.x[bar::PET]=Some(22.0-(self.notice_size(a).0+self.pet_space())/2.0);}
            else if self.island_lyrics_active() {
                // 与歌词共用同一个 `left` 基准：宠物固定贴在封面右侧，
                // 专注模式 / 宽度动画改变 content_width 时也不会漂进歌词区。
                let base=if cfg!(test) {self.lyric_bar_width()} else {self.w.pos.max(self.lyric_bar_width()-self.lyric_focus_space())};
                let pet_center=self.lyric_lane().map(|(p,_)|p).unwrap_or(60.0);
                layout.x[bar::PET]=Some(pet_center-base/2.0);
            }
        }
        // 性能采样：仅在性能页可见或常驻性能槽开启时 tick。
        let performance_visible=!env.fullscreen_hidden && !env.screen_locked &&
            (self.open&&self.page==PERFORMANCE_PAGE || self.settings.show_performance && self.notice.is_none());
        // 上游 v0.6.73 把 tick 改名 tick_requested，多一个「常驻功耗位」参数：
        // 收起态常驻栏若勾了 CPU/GPU 功耗，要继续采样，否则读数一直是「—」；
        // 展开看性能详情时 detail 已涵盖，不必再额外要求。
        let resident_power=if performance_visible && !self.open && self.settings.show_performance {
            self.settings.performance_visible_metrics() & crate::performance::Metric::POWER_MASK
        } else {0};
        self.performance.tick_requested(self.module_on(PERFORMANCE_PAGE),performance_visible,self.open&&self.page==PERFORMANCE_PAGE,self.settings.performance_temperature,resident_power,&ctx);
        if self.page!=PERFORMANCE_PAGE {self.performance.view=None;}
        self.resident.step(layout,dt,ctx.style_of(egui::Theme::Dark).animation_time>0.0&&bar::animations_enabled(),false);
        if self.opts.fetch_lyrics {
            self.poll_lyrics();
        }
        self.update_island_lyric_layout(&ctx);
        self.sync_status_bus();

        self.poll_maa();
        // 胶囊皮肤悬浮在屏幕顶边下方。
        let pill = self.settings.island_shape==model::IslandShape::Pill;
        let top = win.top() + if pill { PILL_GAP } else { 0.0 };
        // 底部停靠：region 等矩形按顶部坐标系算出后要沿窗口垂直中线翻转到下部。
        // 本地漏了这一步，导致 Bottom 时岛体画在 win 底部、裁剪区却在顶部 → 内容被裁掉看不见。
        let bottom=self.dock()==model::Dock::Bottom;
        let orient=|r:Rect| if bottom {
            let axis=win.top()+win.bottom();
            Rect::from_min_max(Pos2::new(r.left(),axis-r.bottom()),Pos2::new(r.right(),axis-r.top()))
        }else{r};
        let side = self.side();
        let dock = self.dock();

        let (hovering_files, plugin_drop_hovered) = self.handle_file_drop(&ctx, env, win, dt);

        // ---------- 输入：悬停 ----------
        let p_prev = self.progress();
        // 上游 v0.6.70：常驻图标/通知与主面板共用停靠中线，必要时一起偏移，
        // 命中区域也跟着挪；否则岛体被屏幕边界推开后，图标的 hover 会落在空处。
        let (offset,badge,notice)=self.bar_parts(win,self.island_rect(win,self.w.pos,self.h.pos));
        let cx = win.center().x+offset.x;
        let hit = if side {self.side_hit_rect(win,p_prev,self.page_height.pos).translate(offset)} else {orient(self.hit_rect(cx, top, p_prev))};
        let page_before=self.page;
        let previous_menu=self.shelf_menu_rect.take();
        let inside = crate::core::frame::cursor_in_rects(env.cursor,hit,previous_menu);
        let can_keep_hover = !env.fullscreen_hidden && !env.screen_locked && self.position_drag.is_none();
        if !can_keep_hover || !self.open && !self.hover_lock {
            self.hover_open_area = None;
        }
        let cursor_from_center = env.cursor.map(|c| c - win.center().to_vec2());
        let opening_area_hovered = self.hover_open_area.zip(cursor_from_center)
            .is_some_and(|(area, cursor)| area.contains(cursor));
        let scroll_input_blocked=ctx.input(|i|i.pointer.any_pressed() || i.key_pressed(egui::Key::Escape));
        self.page_scroll_area=self.page_scroll_area.filter(|area|crate::core::frame::keep_page_scroll_area(
            *area,self.open,self.hover_lock,env.fullscreen_hidden,env.screen_locked,env.cursor,scroll_input_blocked,
        ));
        let page_hover=inside || self.page_scroll_area.is_some();
        // 鼠标停在插件胶囊的快捷热区时也算悬停，避免误收起岛体。
        #[cfg(feature="sdk-js")]
        let blocked=crate::core::frame::pinned_entry_blocks_hover(
            env.cursor,self.open,self.pinned_displays.is_empty(),&self.pinned_entry_rects,
        );
        let page_hover=page_hover && !blocked;
        #[cfg(feature="sdk-js")]
        self.pinned_entry_rects.clear();
        // 展开时穿过面板到通知图标之间的空隙也算悬停；按钮仍只在图标本身响应点击。
        let notice_rects: Vec<Rect> = badge.into_iter().chain(notice).collect();
        let on_notice=crate::core::frame::notice_rect_hovered(
            env.cursor,&notice_rects,self.open,side,hit,self.notice_details_rect(notice),
        );
        if !inside && !opening_area_hovered {
            self.hover_lock = false;
        }
        if env.cursor != self.last_cursor || ctx.input(|i| !i.events.is_empty()) {
            if inside || hovering_files || ctx.input(|i| !i.events.is_empty()) {
                self.last_input = env.t;
            }
            self.last_cursor = env.cursor;
        }
        self.handle_escape(&ctx);
        if !plugin_notice_detail && (!self.is_editing() || self.todo_choosing) && page_hover && self.open && self.reveal > 0.95 {
            let (left, right, esc) = ctx.input(|i| (i.key_pressed(egui::Key::ArrowLeft), i.key_pressed(egui::Key::ArrowRight), i.key_pressed(egui::Key::Escape)));
            let scroll = raw_scroll_y(&ctx);
            if esc { self.hover_lock = true; }
            if (left || right) && !self.todo_choosing {
                self.wheel.reset();
                self.navigate_page(right);
            } else if scroll!=0.0 {
                self.handle_wheel_navigation(&ctx,env,win,scroll,inside);
            }
        } else {self.wheel.reset();}
        let volume_dragging=self.music_volume_open && ctx.is_being_dragged(egui::Id::unique(("card-drag",true,"m-volume-track")));
        if opening_area_hovered && !page_hover && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.hover_lock = true;
        }
        let notices_ok = self.compact_notices() || self.notice.is_none() || self.open;
        let hover_wants_open = crate::core::frame::hover_wants_open(
            page_hover,self.open,opening_area_hovered,self.hover_lock,notices_ok,
        );
        let want = crate::core::frame::expand_wants(
            plugin_notice_detail,self.hold_open,hover_wants_open,self.open,on_notice,
            self.t<self.forced_open_until,self.drag_hot,plugin_drop_hovered,volume_dragging,
            self.is_editing(),
        );
        #[cfg(feature="sdk-js")]
        let want = {
            // 插件交互提示：屏幕锁定/录制/全屏/截图排除时清掉，正常时按 30s 过期。
            // 这段清理不能省——否则浏览器授权请求会永久悬挂，后续交互被卡住。
            if crate::plugin_status_ui::plugin_actions_blocked(env) || plugin_notice_detail {
                self.plugins.clear_island_prompts();
            } else {
                self.plugins.expire_island_prompts();
            }
            want || self.open && (self.plugin_keyboard.is_some() || self.plugins.island_prompt_pending())
        };
        let was_open = self.open;
        self.morph(want, inside, env.t, dt);
        // 长条收窄后仍认原来的悬停位置，实际点击和滚轮继续按展开面板命中。
        if can_keep_hover && !was_open && self.open && hover_wants_open && !self.drag_hot {
            self.hover_open_area = Some(hit.translate(-win.center().to_vec2()));
        }
        let staying_open = self.open && want;
        if !self.drag_departing || staying_open {
            self.drag_a = crate::core::frame::approach_flag(self.drag_a, self.drag_hot, dt);
        }
        if self.drag_departing && (staying_open && self.drag_a <= 0.004
            || !self.open && self.w.settled(PW) && self.h.settled(self.expanded_height())) {
            // 先收完外形再静默恢复页面；保持展开时则等放置框淡出。
            self.drag_departing = false;
            self.drag_a = 0.0;
            if let Some(page) = self.drag_saved.take() {
                self.go(page, if page < SHELF_PAGE { -1.0 } else { 1.0 });
                self.page_from = self.page;
                self.page_t0 = self.t - 1.0;
            }
        }
        self.hold_slot=ctx.animate_bool_with_time(egui::Id::unique("hold-open-slot"),self.shows_hold_open(),0.18);
        // 收起判定靠「离开延迟到了」/「强制停留到点了」，两者都发生在未来某一帧；
        // 而窗口没有输入事件时会睡死，鼠标移开后再没有事件，岛仔就一直停在展开态。
        // 这里替它把下一帧约到状态真会改变的时刻（没人悬停时不白转）。
        if self.open {
            let wake = if !want {
                self.t + LEAVE_DELAY + 0.02
            } else if self.t < self.forced_open_until {
                self.forced_open_until + 0.02
            } else {
                0.0
            };
            if wake > 0.0 {
                ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64((wake - self.t).max(0.01)));
            }
        }
        self.update_pet(env, cx);

        // ---------- 绘制 ----------
        let p = self.progress();
        let (sx, sy) = self.drag_scale();
        // 拿起放大不能超出透明画布，否则两端会被切掉。
        let (max_w, max_h) = if side {(crate::side_dock::SIDE_W, crate::side_dock::SIDE_H)} else {(WIN_W, WIN_H)};
        let (w, h) = ((self.w.pos * sx).min((max_w - 24.0).max(self.w.pos)), (self.h.pos * sy).min((max_h - 24.0).max(self.h.pos)));
        let panel = self.island_rect(win, w, h);
        let (offset,messenger_rect,notice_rect)=self.bar_parts(win,panel);
        let panel=panel.translate(offset);
        let cx=panel.center().x;
        let appear=self.messenger_appear();
        let outside_badge=messenger_rect.filter(|_|appear>0.02);
        let pc = anim::clamp01(p);
        let painter = ui.painter_at(ui.max_rect().expand(40.0));
        let feather = 1.0 / ctx.pixels_per_point();
        let notice_shape=notice_rect.map(|r|Rect::from_min_max(Pos2::new(r.left()-36.0,r.top()),r.max));
        let body=messenger_rect.filter(|_|outside_badge.is_none()).map_or(panel,|badge|panel.union(badge));
        let body=notice_shape.map_or(body,|notice|body.union(notice));
        // 细条点穿：去掉动画门槛 pc，收起过程早期就进入「点击穿透」；
        // minimal_pill 仍保留 pc 门槛，视觉表现完全不变。
        let minimal_strip = self.effective_minimal() && !self.island_lyrics_active() && self.notice.is_none() && self.notification_bell().is_none();
        let minimal_pill = minimal_strip && pc < 0.02;
        let flare = if minimal_pill || pill { 0.0 } else { lerp(5.0, FLARE, pc) };
        let k = (w / PW).clamp(0.3, 1.1);
        let thickness = if side { crate::side_dock::SIDE_BAR_W } else { BAR_H };
        let radius = if minimal_pill { BAR_H_MIN / 2.0 } else if pill { (w.min(h) * 0.5).min(lerp(thickness * 0.5, 26.0, pc)) } else { lerp(12.5, RAD * k.min(1.0), pc) };
        let flare_h = lerp(8.0, FLARE_H, pc);
        let thick = glass::thickness(PH);
        let glass_skin = self.settings.skin.is_glass();
        let layer = painter.layer_id();
        let palette = self.skin_palette();
        // 换色时跳过的图形范围（岛体底色、阴影、吉祥物）。
        let mut keep_colors:Vec<(usize,usize)>=Vec::new();
        // 毛玻璃：真实模糊下保留柔和投影增加层次；无模糊时阴影再减淡一些，保持轻盈。
        let skin_shadow = if !glass_skin {1.0} else if env.glass_blur {0.75} else {0.7};
        // 阴影强度：非液态皮肤走 egui 的 pill_shadow / shadow_docked（strength<=0.01 早退）；
        // 液态皮肤的投影已移到 HLSL 玻璃 pass，开关通过 set_shadow → lightcfg.z 传递，
        // 这里的 shadow_k 对液态皮肤不再使用（island_shadow 闭包里直接跳过）。
        let shadow_k = glass::shadow_alpha(0.0, thick) / 0.12 * skin_shadow;
        // 液态玻璃的投影由 HLSL 在玻璃 pass 里画（见 glass.hlsl 的 outside 分支）：
        // D3D11 栈是「先画玻璃、后画 egui」，egui 侧任何阴影都会盖在折射玻璃上——
        // 迁移前 wgpu 是反过来（阴影先画、paint callback 的玻璃后画），所以那套
        // pill_shadow/shadow_docked 在迁移后全部失效。液态皮肤这里直接不画，
        // 交给 shader 按岛体 SDF 画外阴影，形状/位置/方向天然与玻璃一致。
        // 其他皮肤维持原有 egui 实心阴影观感。
        let liquid_skin = self.settings.skin==model::Skin::Liquid;
        let island_shadow=|r:Rect,flare:f32,flare_h:f32,radius:f32,strength:f32| {
            if liquid_skin {
                // 投影已移到 shader，egui 不画（liquid_shadow 开关在 shader 侧生效）。
            } else if pill {
                pill_shadow(&painter,r,radius,strength);
            } else if side {
                shape::shadow_docked(&painter,r,dock,flare,flare_h,radius,strength);
            } else {
                shape::shadow(&painter,r,flare,flare_h,radius,strength);
            }
        };
        // 拿起时投影加深，像被从屏幕边缘提起来。
        let lifted = self.drag_lift.pos.clamp(0.0, 1.2);
        island_shadow(body, flare, flare_h, radius, (smoothstep(0.1, 0.9, pc) + lifted * 0.9) * shadow_k);
        // 跨屏拖动：靠近屏幕接缝 / 刚落到新屏时，在停靠边画一条短暂提示线。
        let arrival=1.0-smoothstep(0.0,0.12,(self.t-self.crossed_at) as f32);
        if self.seam_guide>0.01 || arrival>0.0 {
            let (center,along)=match dock {
                model::Dock::Left=>(body.left_center()+Vec2::X*2.0,Vec2::Y),
                model::Dock::Right=>(body.right_center()-Vec2::X*2.0,Vec2::Y),
                model::Dock::Bottom=>(body.center_bottom()-Vec2::Y*2.0,Vec2::X),
                model::Dock::Top=>(body.center_top()+Vec2::Y*2.0,Vec2::X),
            };
            let strength=self.seam_guide.max(arrival);
            let length=lerp(6.0,20.0,strength)*(1.0-0.45*arrival);
            painter.line_segment([center-along*length,center+along*length],egui::Stroke::new(2.5,Color32::from_white_alpha((210.0*strength) as u8)));
        }
        if let Some(r)=outside_badge{
            let appear=self.messenger_appear();
            painter.rect_filled(r,r.width()/2.0,paint::alpha(self.glass_fill(),appear));
            if glass_skin {painter.rect_stroke(r,r.width()/2.0,egui::Stroke::new(1.0_f32,paint::alpha(self.glass_rim(),appear)),egui::StrokeKind::Inside);}
        }
        if self.settings.skin==model::Skin::Fluid {
            self.fluid_origin=body.min;
            let art=self.music_artwork.as_ref().map(|(texture,_,_)|texture.id());
            if art!=self.fluid_art || self.player.now.title!=self.fluid_title {
                let tint=if self.player.now.title.is_empty(){crate::fluid::Fluid::neutral()}
                    else if let Some((_,tint,_))=&self.music_artwork{*tint}
                    else{crate::fluid::Fluid::tint_from_title(&self.player.now.title)};
                self.fluid.set_tint(tint);
                self.fluid_art=art;
                self.fluid_title.clone_from(&self.player.now.title);
            }
            self.fluid.set_cursor(env.cursor.filter(|p|body.contains(*p)).map(|p|(p.x-body.left(),p.y-body.top())));
            if !self.open || self.page!=0 || self.player.now.title.is_empty(){self.fluid.set_seek(None,0.0);}
            self.fluid.advance(env.t,dt);
        }
        // 内容坐标系的原点（页内局部点 → 屏幕）要在画岛体之前算出来：
        // 液态玻璃的「控件玻璃」是跟岛体同一个 GPU pass 画的，需要屏幕坐标。
        let origin = self.content_origin(win);
        // 内容只随形体「揭开」：不缩放，按面板裁剪，到 55% 才开始淡入。
        // 提到 paint_body 之前算：控件玻璃的入场弹簧要拿本帧的 reveal 当目标，
        // 晚一帧会让第一下弹跳「迟半拍」。
        let center_guide=self.paint_center_rim(&painter, body, panel, flare, flare_h, radius, env.screen);
        let reveal = if self.open { smoothstep(0.50, 0.97, p) } else { smoothstep(0.55, 0.92, p) };
        self.reveal = reveal;
        self.update_ctl_springs(origin, env);
        self.update_liquid_search();
        self.paint_body(&painter, body, flare, flare_h, radius, feather, origin);
        if lifted > 0.01 {self.paint_lift_halo(&painter, body, flare, flare_h, radius, lifted.min(1.0));}
        let content_from=crate::skin_paint::shape_count(&ctx,layer);
        let clip = panel.intersect(win);
        let base = Card::new(ui, origin, clip);
        #[cfg(feature="sdk-js")]
        { self.plugin_form_focused=false; self.plugin_canvas_frame=None; }
        self.cursor_local = env.cursor.map(|p| base.to_local(p));

        // 侧边常驻日期：与顶栏共用同一份按宿主日期算出的内容。
        let resident_day=if self.settings.resident_date==model::ResidentDate::Off {None}else{
            chrono::NaiveDate::parse_from_str(&env.today,"%Y-%m-%d").ok()
                .and_then(|today|ResidentDay::new(self.settings.resident_date,today))
        };
        let mut top_bar_notice=None;
        let banner=!self.compact_notices()&&self.notice.is_some()&&!self.open;
        let restoring_lyrics=!self.open&&self.notice.is_none()&&self.island_lyrics_active()&&self.hud_notice.as_ref().is_some_and(|a|a.meeting.is_some()||a.source!=crate::extras::AlertSource::Internal);
        let fading_hud=!self.compact_notices()&&!self.open&&self.hud_notice.as_ref().is_some_and(|a|a.is_hud())&&(banner||self.hud_alpha>0.003);
        if fading_hud {
            let from=self.resident.target.width;let to=HUD_W+self.pet_space();
            let width_progress=if (to-from).abs()<1.0 {if banner{1.0}else{0.0}}else{((self.w.pos-from)/(to-from)).clamp(0.0,1.0)};
            let (opacity,header_opacity)=if banner {(self.hud_alpha*smoothstep(0.45,0.85,width_progress),1.0-smoothstep(0.05,0.40,width_progress))}
                else {(self.hud_alpha*smoothstep(0.20,0.60,width_progress),1.0-smoothstep(0.05,0.25,width_progress))};
            if !minimal_pill||pc>0.0 {self.resident_header(&base.faded(header_opacity),panel,cx,pc,reveal,env,resident_day.as_ref());}
            if let Some(a)=self.hud_notice.clone(){
                let clip=panel.intersect(ui.max_rect());
                let interactive=opacity>=0.85 && banner;
                let overlay=Card::new(ui,panel.min+Vec2::new(self.pet_space(),0.0),clip).faded(opacity);
                let overlay=if interactive {overlay}else{overlay.ghost()};
                if interactive && a.title=="系统音量" {top_bar_notice=Some(clip);}
                self.draw_notice(&overlay,panel,&a,&mut cmds);
            }
        }else if banner {
            if let Some(a)=self.notice.clone(){
                let clip=panel.intersect(ui.max_rect());
                top_bar_notice=Some(clip);
                self.draw_notice(&Card::new(ui,panel.min+Vec2::new(self.pet_space(),0.0),clip),panel,&a,&mut cmds);
            }
        }else if !plugin_notice_detail && (!minimal_pill || pc > 0.0) {
            self.resident_header(&base, panel, cx, if restoring_lyrics{0.0}else{pc}, reveal, env, resident_day.as_ref());
        }
        if let Some(rect)=notice_rect {
            let c=Card::new(ui,rect.min,rect.intersect(ui.max_rect()));
            if let Some(a)=self.hud_notice.clone() {
                let opacity=self.hud_alpha*smoothstep(0.45,0.95,self.notice_width.pos/44.0);
                let interactive=self.notice.is_some()&&opacity>=0.85;
                let c=c.faded(opacity);let c=if interactive {c}else{c.ghost()};
                if a.source!=crate::extras::AlertSource::Internal {
                    paint::bell(&c.scaled_static(18.0,15.0,0.85),18.0,15.0,theme::WHITE,paint::bell_swing(self.t-a.at));
                    c.circle(22.0,10.5,2.0,Color32::from_rgb(255,72,72));
                }else{crate::extras::notice_badge(&c,18.0,15.0,&a);}
                let button=crate::quota_ui::bar_tooltip(c.hit(0.0,0.0,36.0,BAR_H,"notice-badge"),format!("{}\n{}",a.display_title(),a.display_body()));
                if interactive {top_bar_notice=Some(button.interact_rect);}
                if button.clicked(){if let Some(kind)=a.health(){self.confirm_health_reminder(kind);}else{self.notice_details=!self.notice_details;}}
            }else if let Some(at)=self.notification_bell() {
                paint::bell(&c.scaled_static(20.0,14.0,1.2),20.0,14.0,theme::WHITE,paint::bell_swing(self.t-at));
                c.circle(24.0,9.5,2.0,Color32::from_rgb(255,72,72));
                if self.module_on(MAIL_PAGE) {
                    let button=c.hit(6.0,0.0,28.0,30.0,"bell-mail");
                    top_bar_notice=Some(button.interact_rect);
                    if button.clicked(){self.show_page(MAIL_PAGE);}
                }
            }
        }
        if let Some(rect)=messenger_rect {
            let from=crate::skin_paint::shape_count(&ctx,layer);
            let c=Card::new(ui,rect.min,rect.intersect(ui.max_rect()));
            if outside_badge.is_some() {
                let c=c.scaled(0.0,0.0,appear);
                self.draw_unread_capsule(&ctx,&c,rect,env.cursor,&mut cmds);
            }else{
                let horizontal=!(self.side() && self.notice.is_none());
                let scale=self.messenger_stack_appear();
                self.draw_unread_stack(&c.scaled(0.0,0.0,scale).faded(scale),horizontal,&mut cmds);
            }
            keep_colors.push((from,crate::skin_paint::shape_count(&ctx,layer)));
        }
        let notice_details=self.notice_details_rect(notice_rect);
        if let Some(rect)=notice_details {
            let radius=if self.hud_notice.as_ref().is_some_and(|a|a.meeting.is_some()){14.0}else{10.0};
            let from=crate::skin_paint::shape_count(&ctx,layer);
            shape::shadow(&painter,rect,0.0,0.0,radius,0.5*shadow_k);
            painter.rect_filled(rect,radius,self.glass_fill());
            if glass_skin {
                painter.rect_stroke(rect,radius,egui::Stroke::new(1.0_f32,self.glass_rim()),egui::StrokeKind::Inside);
            }
            keep_colors.push((from,crate::skin_paint::shape_count(&ctx,layer)));
            self.draw_notice(&Card::new(ui,rect.min,rect.intersect(ui.max_rect())),rect,&self.hud_notice.clone().unwrap(),&mut cmds);
            if ctx.input(|i|i.pointer.any_pressed()&&i.pointer.interact_pos().is_some_and(|p|!rect.contains(p)&&!notice_rect.is_some_and(|r|r.contains(p)))){self.notice_details=false;}
        }
        let pet_alpha=self.pet_a*(1.0-smoothstep(0.0,0.3,pc));
        if pet_alpha>0.004 && !minimal_pill {
            let y=(h.min(self.base_size().1)-BAR_H).max(0.0)/2.0;
            // 吉祥物跟随皮肤换色：浅色底上变成深色版本，保持清晰。
            let fit=if self.island_lyrics_active()||self.notice.is_some(){1.0}else{self.resident_fit()};
            self.pet.draw(&base.scaled(cx-origin.x,15.0,fit).shifted(0.0,y).faded(pet_alpha),cx-origin.x+self.resident.position(bar::PET),self.pet_anim_t,self.skin_palette());
        }
        // 上游 v0.6.70：插件通知详情展开时独占面板，不再绘制普通页面内容。
        #[cfg(windows)]
        if plugin_notice_detail && self.open && reveal > 0.6 {
            self.draw_plugin_notice_detail(&base, &mut cmds);
        }
        if !plugin_notice_detail && reveal > 0.004 && !banner && !restoring_lyrics {
            // 「内容上浮 5px」只属于从胶囊展开那一段（面板还没到基础高度）。
            // 以前直接挂在 reveal 上：切页会改 expanded_height，progress 一回落
            // reveal 就跟着掉，整页内容跟着下滑 5px 再弹回来——这就是切页「上下抖」。
            let bar_h = self.base_size().1;
            let unveil = if self.open && self.h.pos < PH {
                smoothstep(0.50, 0.97, ((self.h.pos - bar_h) / (PH - bar_h).max(1.0)).clamp(0.0, 1.0))
            } else { 1.0 };
            let c = base.shifted(0.0, (1.0 - unveil) * -5.0).faded(reveal);
            let c = if reveal < 0.6 { c.ghost() } else { c };
            if self.calendar.draft.is_some(){self.draw_calendar_editor(&c);}else if self.task_dialog.is_some(){self.draw_task_editor(&c);}else{self.panel_body(&c, env, &mut cmds);}
            self.draw_hold_open(&c);
            if !self.toast_below {self.toast_layer(&c,106.0);}
        }
        // 岛下的确认提示使用独立裁剪区域，收起时跟随岛体下沿。
        let floating_toast=if self.toast_below && self.toast.is_some() {
            // 侧边停靠：提示出现在胶囊正下方，靠边时向内挪，保证完整显示。
            let toast_origin=if side {
                let center=if dock==model::Dock::Left {panel.center().x.max(win.left()+90.0)} else {panel.center().x.min(win.right()-90.0)};
                Pos2::new(center-PW/2.0,panel.top())
            } else {origin};
            self.toast_layer(&Card::new(ui,toast_origin,win),h+8.0)
        }else{None};
        if !plugin_notice_detail && (self.adding||self.editing.is_some()) && reveal > 0.9 && self.page == 4 && self.page_e() > 0.25 {
            self.input_field(ui, origin, &mut cmds);
        }

        if !plugin_notice_detail && self.task_dialog.is_some() && reveal>0.9 {self.task_editor_inputs(ui,origin,&mut cmds);}
        if !plugin_notice_detail && self.calendar.draft.is_some() && reveal>0.9 {self.calendar_editor_inputs(ui,origin,&mut cmds);}

        // ---------- 输出 ----------
        let rel = |r: Rect| r.translate(-win.min.to_vec2());
        let mut region = if side {
            // 侧边：面板从边缘滑出，区域包含肩部（沿边缘上下）与外侧阴影，并一直延伸到屏幕边缘。
            let r=if p > 0.02 || self.open {
                let height=self.expanded_height().max(self.h.pos)*1.08+FLARE*2.0+24.0;
                self.island_rect(win,PW+20.0,height).union(panel.expand(20.0))
            } else {
                let (bw,bh)=self.base_size();
                // 同上：侧边停靠收缩时也要按动画中的尺寸取大，避免两端被裁。
                self.island_rect(win,bw.max(self.w.pos)*SWELL.1+14.0,bh.max(self.h.pos)*SWELL.0+FLARE+16.0).union(panel.expand(12.0))
            };
            if dock==model::Dock::Left {Rect::from_min_max(Pos2::new(win.left(),r.top()),r.max)} else {Rect::from_min_max(r.min,Pos2::new(win.right(),r.bottom()))}
        } else if p > 0.02 || self.open {
            let height=self.expanded_height().max(self.h.pos)*1.08+16.0;
            // 常驻条比展开面板宽时（超长常驻岛），展开开头/收起末尾岛仍比面板宽；
            // 窗口区域按当前岛宽取大，否则两侧会被系统按面板宽度直接切掉（上游 21fe022）。
            Rect::from_center_size(Pos2::new(cx, top + height/2.0), Vec2::new(PW.max(self.w.pos) + FLARE * 2.0 + 56.0, height))
        } else {
            let (bw, bh) = self.base_size();
            // 宽度/高度弹簧还在从旧形态收回时，body 仍按动画中的 w.pos/h.pos 画；
            // 窗口区域若只按新目标 base_size 算，超长常驻条变短的开头几帧
            // 岛体两端会被系统直接裁掉，等弹簧缩到位才恢复。
            // 取「目标与当前」的较大值，保证整个过渡期区域都包住玻璃。
            let width = bw.max(self.w.pos) * SWELL.0 + 24.0;
            let height = bh.max(self.h.pos) * SWELL.1 + 12.0;
            Rect::from_center_size(Pos2::new(cx, top + height / 2.0), Vec2::new(width, height))
        };
        region=orient(region);
        // 拿起放大、辅助线、通知与贴边留白都要并进窗口区域，否则阴影/内容会被裁。
        region=crate::core::frame::extend_window_region(
            region,self.drag_lift.pos,self.drag_stretch.pos,panel,center_guide,messenger_rect,
            notice_shape,notice_details,pill,side,dock,win,
        );
        // 浅色皮肤：把这一帧岛体内容统一换成皮肤配色。
        if let Some(palette)=palette {
            let end=crate::skin_paint::shape_count(&ctx,layer);
            let mut ranges=Vec::new();let mut at=content_from;
            keep_colors.sort();
            for (from,to) in keep_colors {if from>at {ranges.push((at,from));} at=at.max(to);}
            if end>at {ranges.push((at,end));}
            crate::skin_paint::recolor_layer(&ctx,layer,&ranges,&palette);
        }
        // 原生裁剪还需包含悬停提示；只扩大绘制区域，保持桌面点击穿透。
        let mut tooltips=Vec::new();
        ctx.memory(|memory|{
            for layer in memory.areas().visible_layer_ids() {
                if layer.order==egui::Order::Tooltip {
                    if let Some(rect)=memory.area_rect(layer.id){region=region.union(rect.expand(12.0));tooltips.push(rect);}
                }
            }
        });
        // 毛玻璃：窗口区域只取岛体与浮层的真实轮廓，系统模糊不会溢出到透明画布上。
        let glass_region=(glass_skin && self.settings.glass_blur || env.opaque_surface).then(||{
            let outline=|r:Rect,flare:f32,flare_h:f32,radius:f32| if pill {GlassShape::Round(rel(r),radius.min(r.height().min(r.width())*0.5))}
                else if side {GlassShape::Docked{rect:rel(r),dock,flare,flare_h,radius}} else {GlassShape::Notch{rect:rel(r),flare,flare_h,radius}};
            let mut shapes=vec![outline(body,flare,flare_h,radius)];
            if let Some(r)=outside_badge{shapes.push(GlassShape::Round(rel(r),r.width()/2.0));}
            if let Some(r)=notice_details {
                let radius=if self.hud_notice.as_ref().is_some_and(|a|a.meeting.is_some()){14.0}else{10.0};
                shapes.push(GlassShape::Round(rel(r),radius));
            }
            if let Some(r)=floating_toast {shapes.push(GlassShape::Round(rel(r),11.0));}
            shapes.extend(tooltips.iter().map(|r|GlassShape::Round(rel(*r),6.0)));
            shapes
        });
        self.update_position_drag(&ctx,env,dt);
        let transitioning = (self.hold_slot>0.0 && self.hold_slot<1.0) || !self.page_height.settled(self.expanded_height())
            || self.position_drag.is_some() || self.drag_glide.is_some() || !self.drag_lift.settled(1.0) || !self.drag_stretch.settled(1.0) || !self.w.settled(PW)
            || self.center_guide>0.002 || self.center_lock_a>0.002 || self.t-self.center_lock_at<CENTER_SWEEP
            || !self.h.settled(self.expanded_height())
            || self.page_e() < 0.7
            || self.dots.iter().any(|d| !d.settled(16.0))
            || self.hover_since.is_some() && !self.open
            || self.leave_since.is_some()
            || (self.drag_a > 0.001 && self.drag_a < 0.999)
            || self.drag_hot
            || (self.pet_a > 0.001 && self.pet_a < 0.999)
            || !self.resident.settled()
            || self.open && self.page==3 && self.shelf_x.values().any(|s| !s.settled(68.0))
            || self.open && self.page==2 && (!self.water_ring.settled(1.0)
                || self.water_view_t.target != self.water_view as f32 || !self.water_view_t.settled(1.0)
                || !self.sit_view_t.settled(1.0) || !self.sit_t.settled(1.0))
            || self.toast.is_some()
            || self.notification_bell().is_some_and(|at|self.t-at<0.95)
            || self.notice.as_ref().is_some_and(|a|a.source!=crate::extras::AlertSource::Internal&&self.t-a.at<0.95)
            || self.hud_alpha > 0.003 && self.hud_alpha < 0.997
            || !self.notice_width.settled(1.0);
        let pet_visible=self.pet_a>0.01 && !self.open && !minimal_pill;
        let ambient=self.settings.skin==model::Skin::Fluid && self.fluid.animating() || self.pomo.running && (self.open && self.page==1 || !self.open && !minimal_pill && self.notice.is_none() && bar::animations_enabled())
            || self.player.now.playing && (self.open && self.page==0 || !self.open && !minimal_pill && self.notice.is_none() && self.player.now.is_island_media())
            || self.notice.as_ref().is_some_and(|notice|notice.meeting.is_some())
            || self.wireless_animating();
        // 长歌词滚动时必须持续重绘；暂停时也要——人正是这时候才想读完一整句。
        let lyric_scrolling=self.island_lyric_scroll.is_some();
        #[cfg(feature="sdk-js")]
        let (canvas_animating, canvas_scroll, canvas_repaint) = self.plugin_canvas_frame.as_ref().map_or(
            (false,None,None),
            |(_, frame)| (frame.canvas_animating,frame.canvas_scroll,frame.canvas_repaint),
        );
        #[cfg(not(feature="sdk-js"))]
        let (canvas_animating, canvas_scroll, canvas_repaint) = (false,None,None);
        #[cfg(feature="sdk-js")]
        let (pinned_repaint, pinned_animating, _pinned_animation_ended) = {
            let active = self.pinned_frame.animating;
            let ended = std::mem::replace(&mut self.pinned_was_animating, active) && !active;
            (self.pinned_frame.repaint_after, active, ended)
        };
        #[cfg(not(feature="sdk-js"))]
        let (pinned_repaint, pinned_animating, pinned_animation_ended) = (None,false,false);
        let animating=transitioning || ambient || canvas_animating || pinned_animating || lyric_scrolling || pet_visible && self.pet.state!=PetState::Sleeping;
        // 交互形变保持 60 帧，媒体/歌词滚动 30 帧；小表情 20 帧，睡眠 10 帧，静态界面每秒核对提醒。
        // 液态玻璃有自己的档位：1=60fps（动画/悬停/拖动，玻璃要跟手）、2=30fps（静止）。
        // 它必须有别于其它皮肤的「静止 1 秒」——玻璃背景靠持续抓屏刷新，停 1 秒会冻住。
        // 静止档（3=静止刷新率）：无任何动画/环境动效/歌词滚动时降到设置项
        // liquid_idle_fps（默认 15fps），有动静回升 30fps。
        if self.glass_tick==3 && (animating||ambient||lyric_scrolling) {self.glass_tick=2;}
        let cursor_far=!env.cursor.is_some_and(|p|win.expand(24.0).contains(p));
        // 收起深度休眠（设置项可关）：收起 + 无动画 + 鼠标不在岛上（留 24px 余量）
        // + 无通知/吐司 + 无媒体播放，持续 2 分钟 → 整条管线降到 1Hz
        // （抓屏/玻璃/时钟文字都够用）。实测它只省电不省内存——内存大头在
        // 抓屏管线本身，所以留了开关。任何输入事件都会让 egui 立即重绘，
        // 悬停/点击的唤醒是即时的；媒体/通知状态变化最多 1 秒内被发现并回升到 30/60fps。
        let pill_still=pill_still(PillStillInput{
            liquid:self.settings.skin==model::Skin::Liquid,
            open:self.open, cursor_far, transitioning, ambient, lyric_scrolling,
            toast:self.toast.is_some(), media:self.player.now.playing,
            notice:self.notice.is_some(), hud:self.hud_notice.is_none(),
        });
        self.pill_still_since=crate::core::frame::advance_since(pill_still,self.pill_still_since,self.t);
        let deep_sleep=pill_still && self.settings.liquid_deep_sleep && self.pill_still_since.is_some_and(|s|self.t-s>=120.0);
        self.deep_sleep=deep_sleep;
        if !deep_sleep {self.pet_anim_t=self.t;}
        // 收起后的工作集回收：**不**等那 2 分钟的深休眠，也不因为「正在放歌」而永远不回收。
        // 只挡真正会让页面立刻被碰回来的情况：展开中、形变过渡、歌词滚动、吐司/通知。
        // 播放音乐/番茄钟算常驻状态，挡掉它就等于这台机器永远不回收——实测收起 90 秒
        // 内存还挂在 230MB（基线 198MB），用户感知就是「一直不落」。
        let workset_quiet=!self.open && cursor_far && !transitioning && !lyric_scrolling
            && self.toast.is_none() && self.notice.is_none();
        self.workset_quiet_since=crate::core::frame::advance_since(workset_quiet,self.workset_quiet_since,self.t);
        if workset_quiet && self.workset_quiet_since.is_some_and(|s|self.t-s>=WORKSET_IDLE) {
            if self.t>=self.workset_trim_at {
                self.workset_trim_at=self.t+300.0;
                crate::resources::trim_working_set();
            }
        }else{
            self.workset_trim_at=self.t;
        }
        let repaint_after=crate::core::frame::repaint_interval(
            self.glass_tick,deep_sleep,transitioning,ambient,lyric_scrolling,pet_visible,
            self.pet.state==PetState::Sleeping,self.settings.liquid_idle_fps,
            env.interaction_interval,canvas_repaint,pinned_repaint,
        );
        // 注意：上游 v0.6.72 的通用档位曾被合并到此处，和上面的 glass_tick 档位
        // 同名遮蔽——液态玻璃展开动画一结束就掉到 1fps。只保留上面那次计算。
        #[cfg(feature="sdk-js")]
        let repaint_after=if pet_visible {
            repaint_after.min(self.pet.body_frame_delay().unwrap_or(std::time::Duration::MAX))
        } else { repaint_after };
        #[cfg(feature="sdk-js")]
        if page_before!=self.page || !self.open || self.page<PAGE_NAMES.len()
            || self.status_values_blocked(env) {
            crate::plugin_status_ui::clear_sensitive_reveal(&ctx);
        }
        cmds.append(&mut self.pending);
        // 上游 v0.6.72 的命中区需要按窗口偏移 translate(offset)；合并时本地旧版
        // 同名绑定落在后面把它遮蔽了，侧边停靠时 hit/page_scroll_area 会错位。
        let next_hit=if side {self.side_hit_rect(win,self.progress(),self.page_height.pos).translate(offset)} else {orient(self.hit_rect(cx,top,self.progress()))};
        // 翻到较矮页面时，把旧页命中区沿缩短一侧保留一条续滚带（与新页重叠 8px 防抖），
        // 这样鼠标停在旧页区域仍能继续滚轮翻页，也不会因命中区缩小而误收起。
        // 续滚带按最终页高算（上游 v0.6.72），点击区仍跟随当前动画帧。
        if page_before!=self.page && self.open {
            let previous=self.page_scroll_area.map_or(hit,|area|hit.union(area));
            let band_hit=if side {self.side_hit_rect(win,self.progress(),self.expanded_height()).translate(offset)}else{next_hit};
            self.page_scroll_area=env.cursor.filter(|&c|previous.contains(c)).and_then(|c|{
                let mut band=previous;
                if previous.bottom()>band_hit.bottom() && c.y>=band_hit.bottom()-PAGE_EDGE_OVERLAP {
                    band.min.y=band_hit.bottom()-PAGE_EDGE_OVERLAP;
                } else if previous.top()<band_hit.top() && c.y<=band_hit.top()+PAGE_EDGE_OVERLAP {
                    band.max.y=band_hit.top()+PAGE_EDGE_OVERLAP;
                } else { return None; }
                Some(band)
            });
        }
        // 上游 v0.6.72 的 geometry_transitioning/page_transition 只服务于它没有合并进来的
        // FrameOut 字段；本地合并后这里是死代码，删掉避免误以为仍在参与动画判定。
        let editing = self.is_editing();
        #[cfg(feature="sdk-js")]
        let editing = editing || self.plugin_keyboard.is_some() && self.open;
        let shelf_drop_zone = || self.settings.visible_pages[3].then(||rel(if side {self.island_rect(win,PW,self.expanded_height()).translate(offset)} else {orient(Rect::from_min_size(Pos2::new(cx-PW/2.0,top),Vec2::new(PW,96.0)))}));
        #[cfg(all(windows, feature="sdk-js"))]
        let file_drop_zone = self.active_file_drop(env).map(|_| rel(panel.intersect(win))).or_else(shelf_drop_zone);
        #[cfg(not(all(windows, feature="sdk-js")))]
        let file_drop_zone = shelf_drop_zone();
        FrameOut {
            region: rel(floating_toast.into_iter().chain(self.shelf_menu_rect.map(|r|r.union(r + ctx.style_of(egui::Theme::Dark).visuals.popup_shadow.margin()).expand(1.0 / ctx.pixels_per_point()))).fold(region,Rect::union).intersect(ui.max_rect())),
            glass: glass_region,
            hit: rel(next_hit),
            // 极简收起且无通知时点击穿透；strip_rect 就是细条本身的精确矩形。
            watch_outside_hover:opening_area_hovered && !inside,
            click_through: minimal_strip && !self.open && self.position_drag.is_none(),
            strip_rect: (minimal_strip && !self.open && self.position_drag.is_none()).then(|| rel(next_hit)),
            page_scroll_area:self.page_scroll_area.or(canvas_scroll).map(rel),
            notice_hit:notice_shape.into_iter().chain(notice_details).chain(messenger_rect).chain(self.shelf_menu_rect).reduce(|a,b|a.union(b)).map(rel),
            top_bar_notice:top_bar_notice.into_iter().chain(notice_details.map(|r|r.intersect(ui.max_rect()))).filter(|r|r.is_positive()).reduce(|a,b|a.union(b)).map(rel),
            // 合并时上方新增的 file_drop_zone 变量被内联旧表达式遮蔽，插件拖入区被丢弃。
            file_drop_zone,
            expanded: self.open,
            editing,
            animating,
            repaint_after,
            cmds,
        }
    }

    fn hit_rect(&self, cx: f32, top: f32, p: f32) -> Rect {
        let r=self.hit_rect_base(cx,top,p);
        // 胶囊离屏幕顶边有一段空隙：把光标推到屏幕最顶端也要能唤出岛。
        if self.settings.island_shape==model::IslandShape::Pill {Rect::from_min_max(Pos2::new(r.left(),r.top()-PILL_GAP),r.max)} else {r}
    }

    fn hit_rect_base(&self, cx: f32, top: f32, p: f32) -> Rect {
        if self.effective_minimal() && !self.open {
            let (width,height)=self.base_size();
            let width=self.w.pos.min(width);
            let height=self.h.pos.min(height);
            Rect::from_min_size(Pos2::new(cx-width/2.0,top),Vec2::new(width,height))
        } else if self.notice.is_some()&&!self.compact_notices()&&!self.open {
            let (w,h)=self.base_size();Rect::from_min_size(Pos2::new(cx-(w+8.0)/2.0,top),Vec2::new(w+8.0,h+6.0))
        } else if p > 0.04 || self.open {
            Rect::from_min_size(Pos2::new(cx - PW / 2.0 - 4.0, top), Vec2::new(PW + 8.0, self.expanded_height() + 2.0))
        } else {
            let (bw,bh)=self.base_size();
            let (hit_w,hit_h)=(bw+12.0,bh+4.0);
            Rect::from_min_size(Pos2::new(cx-hit_w/2.0,top),Vec2::new(hit_w,hit_h))
        }
    }

    /// 展开后未读胶囊的出现程度：面板基本展开后从面板旁淡入。
    pub(crate) fn messenger_appear(&self)->f32 {
        if self.calendar.draft.is_some() || self.task_dialog.is_some(){return 0.0;}
        smoothstep(0.0,1.0,anim::clamp01((self.progress()-0.7)/0.3))
    }
    fn messenger_stack_appear(&self)->f32 {1.0-smoothstep(0.04,0.30,self.progress())}
    /// 同一来源有多个账号时给图标编号（1、2…）；只有一个账号不编号。
    pub(crate) fn unread_tag(&self,i:usize)->Option<usize>{
        let unread=self.pending_messengers.get(i)?;let source=unread.source;
        if unread.unidentified(){return None;}
        let known=|u:&&Unread|u.source==source && (!source.adapter().keep_unidentified || u.pid!=0);
        let same=self.pending_messengers.iter().filter(known).count();
        (same>1).then(||self.pending_messengers[..=i].iter().filter(known).count())
    }
    fn unread_id(&self,i:usize)->String{
        let name=self.pending_messengers[i].source.name();
        let n=self.pending_messengers[..=i].iter().filter(|u|u.source==self.pending_messengers[i].source).count();
        if n>1{format!("{name}{n}")}else{name.to_string()}
    }
    /// 展开胶囊高度：一个是圆，两个是短胶囊，三个及以上与面板等高（多出的滚动）。
    fn unread_capsule_height(&self,panel_h:f32)->f32 {
        let n=self.unread_count();
        if n>=3 {panel_h} else {4.0+UNREAD_SLOT*n as f32}
    }
    pub(crate) fn unread_top_inset(&self)->f32 {if self.dock()==model::Dock::Top {UNREAD_GAP}else{0.0}}
    fn unread_slot(&self,height:f32)->f32 {
        if self.unread_count()>=3 {(height-4.0)/3.0} else {UNREAD_SLOT}
    }
    fn unread_count(&self)->usize {
        let count=self.pending_messengers.len()+self.health_badges().len();
        #[cfg(windows)]
        let count=count+self.plugin_notice_ui.item_count();
        count
    }
    /// 收起时叠放的来源图标，每个客户端各占一个。
    fn unread_sources(&self)->Vec<Messenger>{
        let mut sources=Vec::new();
        for u in &self.pending_messengers {if !sources.contains(&u.source){sources.push(u.source);}}
        sources
    }
    /// 收起时叠放区沿胶囊方向的长度。
    fn unread_stack_len(&self,horizontal:bool)->f32 {
        let icons=self.unread_sources().len()+self.health_badges().len();
        #[cfg(windows)]
        let icons=icons+self.plugin_notice_ui.collapsed_count();
        let icons=icons as f32;
        if icons==0.0 {0.0}else{32.0+unread_step(horizontal)*(icons-1.0)}
    }
    /// 常驻区沿停靠方向能占的最大长度（扣掉未读叠放区）。
    pub(crate) fn resident_limit(&self)->f32 {
        let limit=if self.side() {
            crate::side_dock::SIDE_H-24.0
        }else{
            self.screen.map_or(WIN_W,|screen|screen.width().min(WIN_W))-32.0
        };
        (limit-self.unread_stack_len(!self.side())).max(1.0)
    }

    /// 上游 v0.6.70：并入岛体的图标与主内容共用停靠中线；展开后独立显示的胶囊自行定位。
    fn bar_parts(&self,win:Rect,panel:Rect)->(Vec2,Option<Rect>,Option<Rect>) {
        let badge=self.messenger_badge_rect(win,panel);
        let notice=self.notice_rect(panel);
        let merged=badge.filter(|_|self.messenger_appear()<=0.02).into_iter().chain(notice);
        let body=merged.fold(panel,Rect::union);
        let bounds=self.screen.map_or(win,|screen|screen.intersect(win));
        let along=|center:f32,mid:f32,low:f32,high:f32|{
            let shift=center-mid;
            if low<=high {shift.clamp(low,high)}else{shift}
        };
        let offset=if self.side(){
            // 高面板展开时避开屏幕上下边缘，同时给肩部和阴影留空间。
            let margin=FLARE+4.0;
            let low=bounds.top()+margin-body.top();
            let high=bounds.bottom()-margin-body.bottom();
            let shift=if low<=high {along(win.center().y,body.center().y,low,high)}
                else {bounds.center().y-body.center().y};
            Vec2::new(0.0,shift)
        }else if body==panel{
            Vec2::ZERO
        }else{
            Vec2::new(along(win.center().x,body.center().x,bounds.left()-body.left(),bounds.right()-body.right()),0.0)
        };
        (offset,badge.map(|r|r.translate(offset)),notice.map(|r|r.translate(offset)))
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

    /// 展开后的未读胶囊：每个账号一个图标，点击跳到对应窗口；超过三个时滚轮翻看。
    fn draw_unread_capsule(&mut self,ctx:&egui::Context,c:&Card,rect:Rect,cursor:Option<Pos2>,cmds:&mut Vec<Cmd>){
        let n=self.unread_count();
        let height=rect.height()/c.s;
        let slot=self.unread_slot(height);
        let max_scroll=(n as f32-3.0).max(0.0)*slot;
        if max_scroll>0.0 && cursor.is_some_and(|p|rect.contains(p)) {
            let delta=raw_scroll_y(ctx);
            self.messenger_scroll-=delta*0.5;
        }
        self.messenger_scroll=self.messenger_scroll.clamp(0.0,max_scroll);
        let c=c.faded(self.messenger_appear());
        let inner=c.clipped(0.0,2.0,UNREAD_W,height-4.0);
        let x=UNREAD_W/2.0;
        for i in 0..self.pending_messengers.len() {
            let u=self.pending_messengers[i];
            let cy=2.0+slot*(i as f32+0.5)-self.messenger_scroll;
            if cy< -slot || cy>height+slot {continue;}
            let scale=u.source.adapter().icon_scale;
            crate::extras::messenger_icon(&inner.scaled(x,cy,scale),x,cy,u.source);
            inner.circle(x+10.0,cy-9.0,2.6,Color32::from_rgb(255,72,72));
            let tag=self.unread_tag(i).map(|tag|tag.to_string()).or_else(||(u.unidentified()).then(||"?".to_string()));
            if let Some(tag)=tag{
                inner.circle(x+10.0,cy+8.5,6.0,Color32::from_gray(238));
                inner.centered_text(x+10.0,cy+8.5,&tag,8.5,W::Bold,Color32::from_gray(28),H::Center);
            }
            let name=if u.unidentified(){crate::t!("app.account_unconfirmed", arg0 = u.source.name())}
                else{match self.unread_tag(i){Some(n)=>crate::t!("app.account_n", arg0 = u.source.name(), n = n),None=>u.source.name().to_string()}};
            let button=inner.hit(0.0,cy-slot/2.0,UNREAD_W,slot,self.unread_id(i)).on_hover_text(crate::t!("app.open_name", name = name));
            if button.clicked(){cmds.push(Cmd::ViewMessenger(u));}
        }
        // 上游 v0.6.70：插件通知与消息、额度徽标共用同一条滚动胶囊。
        let health=self.health_badges();
        let health_offset=self.pending_messengers.len();
        #[cfg(windows)]
        self.draw_plugin_notice_capsule(&inner,health_offset+health.len(),slot,height,self.messenger_scroll,UNREAD_W,cmds);
        for (i,kind) in health.into_iter().enumerate() {
            let cy=2.0+slot*((health_offset+i) as f32+0.5)-self.messenger_scroll;
            if cy< -slot || cy>height+slot {continue;}
            kind.icon(&inner,x,cy,0.8);
            inner.circle(x+10.0,cy-9.0,2.6,Color32::from_rgb(255,59,48));
            let button=crate::quota_ui::bar_tooltip(inner.hit(0.0,cy-slot/2.0,UNREAD_W,slot,kind.id().to_string()),crate::t!("app.click_to_acknowledge_and_reset", arg0 = kind.label()));
            if button.clicked(){self.confirm_health_reminder(kind);}
        }
        if max_scroll>0.0 {
            // 还有没露出的图标：上下边缘各一条淡淡的指示。
            let ink=paint::alpha(theme::WHITE,0.35);
            if self.messenger_scroll>0.5 {c.fill(x-6.0,4.0,12.0,2.0,1.0,ink);}
            if self.messenger_scroll<max_scroll-0.5 {c.fill(x-6.0,height-6.0,12.0,2.0,1.0,ink);}
        }
    }

    /// 收起时的未读入口：每个来源一个图标加小红点（同一来源多个账号合成一个）。只有一条时点它直接跳转，多条时展开面板挑选。
    fn draw_unread_stack(&mut self,c:&Card,horizontal:bool,cmds:&mut Vec<Cmd>){
        let sources=self.unread_sources();
        let health=self.health_badges();
        let count=self.pending_messengers.len();
        let icons=sources.len()+health.len();
        #[cfg(windows)]
        let icons=icons+self.plugin_notice_ui.collapsed_count();
        let step=unread_step(horizontal);
        let at=|k:usize|if horizontal {(16.0+step*k as f32,14.0)}else{(16.0,14.0+step*k as f32)};
        for k in 0..sources.len() {
            let (x,y)=at(k);
            let scale=sources[k].adapter().collapsed_icon_scale;
            crate::extras::messenger_icon(&c.scaled(x,y,scale),x,y,sources[k]);
        }
        for (i,kind) in health.iter().enumerate(){let (x,y)=at(sources.len()+i);kind.icon(c,x,y,0.7);}
        // 每个来源图标右上角一个小红点，不显示数字；插件徽标自带状态点。
        for k in 0..sources.len()+health.len() {let (x,y)=at(k);c.circle(x+8.0,y-7.0,2.6,Color32::from_rgb(255,59,48));}
        let length=self.unread_stack_len(horizontal);
        let messenger_length=if icons==sources.len(){length}else{sources.len() as f32*step+if horizontal{5.0}else{3.0}};
        let (w,h)=if horizontal {(messenger_length,BAR_H)}else{(32.0,messenger_length)};
        if count==1 {
            let u=self.pending_messengers[0];
            let button=c.hit(0.0,0.0,w,h,u.source.name()).on_hover_text(crate::t!("app.open", arg0 = u.source.name()));
            if button.clicked(){cmds.push(Cmd::ViewMessenger(u));}
        }else if count>1 {
            let button=c.hit(0.0,0.0,w,h,"messenger-stack").on_hover_text(crate::t!("app.unread_count_expand_to_choose", count = count));
            if button.clicked(){self.reveal_unread();}
        }
        // 上游 v0.6.70：插件通知的收起徽标接着消息/额度图标排布，各自可点开。
        #[cfg(windows)]
        self.draw_plugin_notice_stack(c,horizontal,sources.len()+health.len(),step,length,cmds);
        for (i,kind) in health.into_iter().enumerate() {
            let k=sources.len()+i;
            let (x,y)=at(k);
            let start=if k==0{0.0}else{(if horizontal{x}else{y})-step/2.0};
            let end=if k+1==icons{length}else{(if horizontal{x}else{y})+step/2.0};
            let button=if horizontal{c.hit(start,0.0,end-start,BAR_H,kind.id().to_string())}else{c.hit(0.0,start,32.0,end-start,kind.id().to_string())};
            if crate::quota_ui::bar_tooltip(button,crate::t!("app.click_to_acknowledge_and_reset", arg0 = kind.label())).clicked(){self.confirm_health_reminder(kind);}
        }
    }
    /// 展开面板，让旁边的未读胶囊露出来。
    pub(crate) fn reveal_unread(&mut self){
        self.notice=None;
        self.open=true; self.forced_open_until=self.t+4.0;
        let target_h=self.expanded_height();
        self.tune_open(PW,target_h);
    }
    /// 测试专用：直接设定材质明暗系数，验证两套主题的选择逻辑。
    #[cfg(test)]
    pub(crate) fn set_liquid_k_for_test(&mut self, v: f32) {
        self.liquid_k = v;
    }

    /// 设置页预览用的岛体底色：没有真实模糊，毛玻璃按较实的玻璃表现。
    pub(crate) fn preview_fill(&self)->Color32 {
        match self.settings.skin {
            model::Skin::GlassDark=>{let (r,g,b)=glass::GROUND_DARK;Color32::from_rgba_unmultiplied(r,g,b,215)}
            model::Skin::GlassLight=>{let [r,g,b]=glass::LIGHT_GROUND.map(|v|(v*255.0).round() as u8);Color32::from_rgba_unmultiplied(r,g,b,225)}
            _=>self.glass_fill(),
        }
    }

    /// 岛体底色：经典为纯黑；奶油为暖白；毛玻璃按当前着色量叠加深色或浅色玻璃。
    fn glass_fill(&self)->Color32 {
        let alpha=(self.glass_tint.clamp(0.0,1.0)*255.0).round() as u8;
        match self.settings.skin {
            model::Skin::GlassDark=>{let (r,g,b)=glass::GROUND_DARK;Color32::from_rgba_unmultiplied(r,g,b,alpha)}
            model::Skin::GlassLight=>{let [r,g,b]=glass::LIGHT_GROUND.map(|v|(v*255.0).round() as u8);Color32::from_rgba_unmultiplied(r,g,b,alpha)}
            model::Skin::Cream=>{let [r,g,b]=crate::skin_paint::CREAM.paper;Color32::from_rgb(r,g,b)}
            model::Skin::Classic=>Color32::BLACK,
            model::Skin::Fluid=>self.fluid.compose(0.5,0.5,1.0,1.0,0.0),
            model::Skin::Liquid=>if self.liquid_k>0.5 {Color32::from_rgba_unmultiplied(248,248,250,215)}else{Color32::from_rgba_unmultiplied(24,27,33,215)},
        }
    }

    /// 毛玻璃边缘高光：浅色玻璃更亮，像苹果的玻璃边缘。
    fn glass_rim(&self)->Color32 {
        let strength=if self.settings.skin==model::Skin::GlassLight {0.55} else {glass::rim_alpha()*0.7};
        Color32::from_white_alpha((255.0*strength).round() as u8)
    }

    /// 绘制岛体（或通知胶囊）的本体：经典皮肤为纯黑；毛玻璃为着色底 + 顶部柔光 + 边缘高光。
    fn paint_body(&mut self,painter:&egui::Painter,rect:Rect,flare:f32,flare_h:f32,radius:f32,feather:f32,origin:Pos2){
        let skin=self.settings.skin;
        // 非液态皮肤不画 HLSL 玻璃：必须显式关掉，否则会沿用上一次液态皮肤
        // 发布的 body_rect（通常是收起态），在悬浮云/毛玻璃背景里留下不会随展开
        // 变大的折射残影。渲染循环的玻璃参数在 UI 之前构建，双保险见 winit_runner。
        if skin!=model::Skin::Liquid {crate::gpu_glass::set_active(false);}
        if skin==model::Skin::Liquid {
            // 显示器拓扑刚变过（切扩展/复制/仅主屏）后的稳定期：桌面还在播重建动画，
            // 抓屏会拿到「向内收拢 + 四周发黑」的中间态，旧纹理也是旧拓扑的画面。
            // 这一小段（2s）临时回退成纯色玻璃，比继续用旧画面花掉要好。
            if crate::wgc::settling() {
                let (r,g,b)=if self.liquid_k>0.5 {(248u8,248u8,250u8)}else{(24u8,27u8,33u8)};
                painter.rect_filled(rect,radius,Color32::from_rgba_unmultiplied(r,g,b,225));
                painter.rect_stroke(rect,radius,egui::Stroke::new(1.0_f32,Color32::from_white_alpha(80)),egui::StrokeKind::Inside);
                return;
            }
            self.paint_gpu_glass(painter,rect,flare,flare_h,radius,origin);
            return;
        }
        if skin==model::Skin::Fluid {
            // 胶囊 + 顶部停靠：和毛玻璃共用 egui 的精确圆角矩形，颜色走一张小纹理。
            // 旧的「按行梯形条 + 折线圆弧 + 手工羽化带」只在悬浮云上用，
            // 直线转圆弧处的折角感正是它独有、毛玻璃没有的瑕疵。
            if self.settings.island_shape==model::IslandShape::Pill && !self.dock().is_side() {
                self.paint_fluid_pill(painter,rect,radius);
                return;
            }
            let pill=self.settings.island_shape==model::IslandShape::Pill;
            let (map,frame)=shape::EdgeMap::of(rect,if pill {model::Dock::Top}else{self.dock()});
            let mut rows=shape::sections(frame,flare,flare_h,radius);
            if pill {
                let mid=frame.center().y;
                rows.retain(|row|row.0>mid && row.0>=frame.bottom()-radius);
                let top=rows.iter().rev().map(|&(y,l,r)|(2.0*mid-y,l,r)).collect::<Vec<_>>();
                rows.splice(0..0,top);
            }
            let expand=self.progress().clamp(0.0,1.0);
            let mut mesh=shape::shade_mesh(frame,rows,feather,&|x,y|{
                let p=map.apply(Pos2::new(x,y))-rect.min;
                self.fluid.compose(p.x,p.y,rect.width(),rect.height(),expand)
            });
            if self.dock().is_side() && !pill {
                for vertex in &mut mesh.vertices {vertex.pos=map.apply(vertex.pos);}
            }
            painter.add(egui::Shape::mesh(mesh));
            return;
        }
        if self.settings.island_shape==model::IslandShape::Pill {
            let radius=radius.min(rect.height().min(rect.width())*0.5);
            painter.rect_filled(rect,radius,self.glass_fill());
            if skin.is_glass() && rect.height()>=10.0 {
                painter.rect_stroke(rect,radius,egui::Stroke::new(1.0_f32,self.glass_rim()),egui::StrokeKind::Inside);
            }
            return;
        }
        let dock=self.dock();
        if dock.is_side() {
            shape::fill_docked(painter,rect,dock,flare,flare_h,radius,self.glass_fill(),feather);
            if !skin.is_glass() {return;}
            if skin==model::Skin::GlassLight {
                let sheen=Color32::from_white_alpha(15);
                shape::fill_gradient_docked(painter,rect,dock,flare,flare_h,radius,sheen,Color32::TRANSPARENT,(rect.width()*0.6).min(64.0),feather);
            }
            if rect.height()>=20.0 && rect.width()>=10.0 {
                let edge=if dock==model::Dock::Left {Rect::from_min_max(rect.min+Vec2::new(0.0,0.5),rect.max-Vec2::new(0.5,0.5))}
                    else {Rect::from_min_max(rect.min+Vec2::new(0.5,0.5),rect.max-Vec2::new(0.0,0.5))};
                painter.add(egui::Shape::line(shape::outline_docked(edge,dock,flare,flare_h,(radius-0.5).max(0.0)),egui::Stroke::new(1.0_f32,self.glass_rim())));
            }
            return;
        }
        shape::fill(painter,rect,flare,flare_h,radius,self.glass_fill(),feather);
        if !skin.is_glass() {return;}
        // 玻璃厚度带来的上亮下暗：顶部白光在前 60% 高度（最多 64 点）内淡出；浅色玻璃更亮。
        if skin==model::Skin::GlassLight {
            let sheen=Color32::from_white_alpha(15);
            shape::fill_gradient(painter,rect,flare,flare_h,radius,sheen,Color32::TRANSPARENT,(rect.height()*0.6).min(64.0),feather);
        }
        if rect.height()>=10.0 && rect.width()>=20.0 {
            let edge=Rect::from_min_max(rect.min+Vec2::new(0.5,0.0),rect.max-Vec2::new(0.5,0.5));
            painter.add(egui::Shape::line(shape::outline(edge,flare,flare_h,(radius-0.5).max(0.0)),egui::Stroke::new(1.0_f32,self.glass_rim())));
        }
    }

    /// 控件能不能走 GPU 玻璃：内容揭开、没有二级页/任务弹窗。
    ///
    /// 日程编辑器**放行**：整页表单的按钮（全天/提醒分段/删除/取消/保存）都注册了
    /// 控件几何，透镜跟图标逐像素对齐；编辑器替换了 panel_body，chrome 控件在
    /// `ctl_geom` 里一并消失。二级页与任务弹窗仍回矢量（那里的控件没注册几何）。
    /// 翻页过渡**也放行**：新页控件随 `page_slide_tx()` 平移，透镜在 `glass_controls`
    /// 里同步平移就能对上；面板高度变化与展开/折叠共用 morph 折射增强。
    /// 之前过渡期回退矢量版，浅材质下白边要靠 `glass_chrome` 保，而且没有折射，
    /// 质感差一档 —— 翻一次页「玻璃变贴纸再变回玻璃」，观感跳。
    pub(crate) fn ctl_glass_ready(&self)->bool{
        if self.subpage.is_some() {return false;}
        self.ctl_glass_ready_for_controls()
    }

    /// 岛内设置页（subpage）原来整段禁掉 GPU 控件，导致专注设置的时间 ± 按钮
    /// 只有矢量淡底、没有真折射。主体仍有玻璃，所以这里单独放行控件透镜。
    pub(crate) fn ctl_glass_ready_for_controls(&self)->bool{
        if self.settings.skin!=model::Skin::Liquid {return false;}
        // 拓扑变化后的稳定期内纹理是旧屏内容，控件一并回退矢量版本。
        if crate::wgc::settling() {return false;}
        if !self.open || self.reveal<0.6 {return false;}
        if self.task_dialog.is_some() {return false;}
        // 展开动画一揭开内容（reveal>=0.6）就放行 GPU 透镜，整段展开都有真玻璃；
        // 不再等 progress>=0.985，否则展开期只能画矢量淡底，接管帧质感会跳。
        true
    }

    /// 进度条底槽的 (x, 宽, y)（面板局部坐标），和 pages.rs `page_media` 同一套公式。
    pub(crate) fn seek_bar_geom(&self)->(f32,f32,f32){
        let with_lyrics=!self.player.now.title.is_empty() && self.show_lyrics && !self.video_page();
        if with_lyrics {(44.0,176.0,82.0)}else{(96.0,221.0,92.6)}
    }

    /// 进度条圆钮的圆心与半径（面板局部坐标），和 pages.rs `page_media` 同一套公式。
    /// GPU 玻璃圆钮与矢量圆钮共用它，保证逐像素对齐。
    pub(crate) fn seek_geom(&self)->(f32,f32,f32){
        let (bx,bw,by)=self.seek_bar_geom();
        let np=&self.player.now;
        // 拖动中的实时值优先 —— 否则拖动时填充条跟手跑、GPU 圆钮停在旧位置。
        let pending=self.music_seek_drag.or_else(||self.music_seek_ui.as_ref().filter(|(_,t)|*t==np.title).map(|(t,_)|*t));
        let restart=self.music_restart_at.filter(|at|self.t<at+1.5).map(|at|(self.t-at).max(0.0));
        let position=pending.unwrap_or_else(||match restart {
            Some(fresh) if np.position>fresh+1.0 => fresh,
            _ => np.position,
        });
        let frac=if np.duration>0.0 {(position/np.duration).clamp(0.0,1.0) as f32}else{0.0};
        (bx+bw*frac, by, 5.5)
    }

    /// 控件在面板局部坐标里的几何：(矩形, 圆角)。不显示的控件返回 `None`。
    /// `page` 参数用于翻页过渡计算旧页控件；常规绘制传 `self.page`。
    ///
    /// 坐标必须和 pages.rs / `nav()` / `panel_body()` 里画的那一份**逐像素一致**，
    /// 否则玻璃会错开自己的图标。
    pub(crate) fn ctl_geom(&self,ctl:Ctl)->Option<(Rect,f32)>{
        self.ctl_geom_for(ctl,self.page)
    }

    fn ctl_geom_for(&self,ctl:Ctl,page:usize)->Option<(Rect,f32)>{
        // 音乐页与浏览器视频页共用 page_media 的同一套控件几何（视频页的"词"换成"打开"、
        // 有进度条/切歌/播放，但没有音量与岛上歌词），所以控件玻璃都要上 GPU ——
        // 以前这里写死 `!video_page()`，导致视频进度条只剩矢量白点、没有液态折射。
        let media=page==0 && self.subpage.is_none();
        let music=media && !self.video_page();
        let has=!self.player.now.title.is_empty();
        let disc=|x:f32,y:f32,r:f32|(Rect::from_center_size(Pos2::new(x,y),Vec2::splat(r*2.0)),r);
        let arrow_y=self.nav_arrow_y();
        // 日程编辑器/任务弹窗整页替换 panel_body，齿轮与翻页箭头都不画 ——
        // 几何也要跟着消失，否则 GPU 会画出一颗没有图标的空透镜。
        let chrome_gone=self.calendar.draft.is_some() || self.task_dialog.is_some();
        // 日程编辑器整页替换 panel_body：日期/时间选择器打开时表单提前 return 不画，
        // 若这里仍发布 Cal* 几何，HLSL 只剩一圈白边，落在日历网格/时间滚轮上成空心胶囊。
        let editor=self.calendar.draft.as_ref().filter(|d|d.picker.is_none());
        Some(match ctl {
            Ctl::Gear=>{if chrome_gone {return None;} disc(394.0,18.0,13.0)}
            Ctl::Lyric=>{if !media||!has {return None;} disc(74.0,118.0,MEDIA_CTL_R)}
            Ctl::Prev=>{if !media||!has {return None;} disc(162.0,118.0,MEDIA_CTL_R)}
            Ctl::Play=>{if !media||!has {return None;} disc(210.5,118.0,MEDIA_CTL_R)}
            Ctl::Next=>{if !media||!has {return None;} disc(258.0,118.0,MEDIA_CTL_R)}
            Ctl::Volume=>{if !music||!has {return None;} disc(367.0,118.0,MEDIA_CTL_R)}
            Ctl::IslandLyrics=>{
                if !music||!has||self.side() {return None;}
                (Rect::from_min_size(Pos2::new(279.0,108.0),Vec2::new(68.0,20.0)),10.0)
            }
            Ctl::NavL=>{if !self.nav_arrows_visible() || chrome_gone || self.subpage.is_some() {return None;} disc(21.0,arrow_y,12.0)}
            Ctl::NavR=>{if !self.nav_arrows_visible() || chrome_gone || self.subpage.is_some() {return None;} disc(398.0,arrow_y,12.0)}
            // 进度条圆钮：位置随播放进度移动，和 pages.rs 共用 seek_geom() 保证对齐。
            // 形状按 LiquidGlass-Pack-v2 的滑块圆钮标准：未拖是横向小胶囊（50×36 的
            // 比例 → 本坐标 28×20）、不着重放大（mag=1，就是一块浅玻璃）；拖动时整体
            // ×(1+0.9·sp)≈1.9 变成放大镜（mag 同步 1→1.9），压在进度条上自然透出
            // 「左半已播色、右半未播色」的折射，不用额外的着色通道。
            Ctl::Seek=>{
                if !media||!has {return None;}
                let (x,y,_r)=self.seek_geom();
                let sp=self.seek_drag.pos.clamp(0.0,1.0);
                let k=1.0+0.9*sp;
                (Rect::from_center_size(Pos2::new(x,y),Vec2::new(28.0*k,20.0*k)),10.0*k)
            }
            // 专注页「专注 / 休息」分段按钮：中心点的 x 由调用时传入的布局决定，
            // 这里给出固定锚点（和 pages.rs page_focus 的分段按钮一致）。
            Ctl::Focus=>{
                if page!=1 || self.subpage.is_some() {return None;}
                focus_tab_geom(true)
            }
            Ctl::Rest=>{
                if page!=1 || self.subpage.is_some() {return None;}
                focus_tab_geom(false)
            }
            // 额度页「添加账号」：只在无账号的引导态出现（quota_ui 同一条件）。
            Ctl::QuotaAdd=>{
                if page!=6 || self.subpage.is_some() || self.quota.config.selected_index().is_some() {return None;}
                (Rect::from_min_size(Pos2::new(43.0,92.0),Vec2::new(94.0,24.0)),12.0)
            }
            // 日历页「＋ 新增」：编辑器打开时整页被表单替换，按钮随之消失。
            Ctl::CalAdd=>{
                if page!=CALENDAR_PAGE || self.calendar.draft.is_some() {return None;}
                (Rect::from_min_size(Pos2::new(101.0,9.0),Vec2::new(46.0,18.0)),9.0)
            }
            // 日程编辑器（calendar_editor.rs 同一套坐标）。编辑器替换了 panel_body，
            // 齿轮/箭头本就不画，所以这里没有 chrome 控件，槽位很宽裕。
            Ctl::CalAllDay=>{
                if editor.is_none() {return None;}
                (Rect::from_min_size(Pos2::new(294.0,72.0),Vec2::new(76.0,21.0)),10.5)
            }
            Ctl::CalRem0|Ctl::CalRem1|Ctl::CalRem2|Ctl::CalRem3|Ctl::CalRem4=>{
                let Some(d)=editor else {return None;};
                let i=ctl.rem_index();
                // 分段数量与宽度随「全天」变：全天 2 个 126 宽，否则 5 个 54 宽。
                let (count,width)=if d.all_day {(2usize,126.0)}else{(5usize,54.0)};
                if i>=count {return None;}
                let x=86.0+i as f32*(width+3.0);
                (Rect::from_min_size(Pos2::new(x,136.0),Vec2::new(width,21.0)),10.5)
            }
            Ctl::CalDelete=>{
                if editor.is_none_or(|d|d.uid.is_none()) {return None;}
                (Rect::from_min_size(Pos2::new(43.0,188.0),Vec2::new(82.0,22.0)),11.0)
            }
            Ctl::CalCancel=>{
                if editor.is_none() {return None;}
                (Rect::from_min_size(Pos2::new(224.0,188.0),Vec2::new(64.0,22.0)),11.0)
            }
            Ctl::CalSave=>{
                if editor.is_none() {return None;}
                (Rect::from_min_size(Pos2::new(298.0,188.0),Vec2::new(72.0,22.0)),11.0)
            }
            // 邮件页「全部/未读」滑动指示器（Pack-v2 demo 的 tab）：单个透镜随弹簧
            // 在两段之间滑动，滑动时横向拉伸、纵向略压（st），按压果冻（sc）。
            // 段中心：list_x+26 与 list_x+82 —— 透镜中心必须逐像素对齐文字。
            Ctl::MailTab=>{
                if page!=5 || self.subpage.is_some() || self.mail.open_uid.is_some()
                    || self.mail.manage.trash_open || self.mail.accounts.is_empty() {return None;}
                let (list_x,tab_w,tab_gap,_,_)=self.mail_filter_layout();
                let s=self.mail_tab.pos.clamp(-0.25,1.25);
                let st=(self.mail_tab.vel.abs()*0.06).min(0.5);
                let sc=1.0+0.3*self.ctl_press[Ctl::MailTab.idx()].pos.clamp(0.0,1.3);
                let w=tab_w*(1.0+st)*sc;
                let h=(19.0*(1.0-st*0.35)*sc).min(19.0);
                // 透镜中心 = 当前段中心，逐像素对齐 pages.rs 的文字（滑动位置随 s）。
                (Rect::from_center_size(Pos2::new(list_x+tab_w/2.0+(tab_w+tab_gap)*s,42.5),Vec2::new(w,h)),(h*0.5).min(9.5))
            }
            // 「全部账号」筛选 chip：收件箱与回收站同一坐标（pages.rs 两个分支共用）。
            // 邮件详情页整页换正文，工具栏不在，几何随之消失。
            Ctl::MailAccount=>{
                if page!=5 || self.subpage.is_some() || self.mail.open_uid.is_some()
                    || self.mail.accounts.is_empty() {return None;}
                let (_,_,_,acct_x,acct_w)=self.mail_filter_layout();
                (Rect::from_min_size(Pos2::new(acct_x,33.0),Vec2::new(acct_w,19.0)),9.5)
            }
            // 邮件页空态「去添加」：只在无账号的引导态出现（pages.rs page_mail 同一条件）。
            Ctl::MailSetup=>{
                if page!=5 || self.subpage.is_some() || !self.mail.accounts.is_empty() {return None;}
                (Rect::from_min_size(Pos2::new(42.0,88.0),Vec2::new(84.0,26.0)),13.0)
            }
            // 专注页刷新时间圆钮（pages.rs page_focus 的 f-reset）。
            Ctl::FocusReset=>{
                if page!=1 || self.subpage.is_some() {return None;}
                disc(329.0,50.0,11.0)
            }
            // 专注设置页两行时间加减按钮（extras.rs page_settings category 2）。
            Ctl::FocusMinus0=>{if page!=1 || self.subpage!=Some(1) {return None;} (Rect::from_min_size(Pos2::new(131.0,53.0),Vec2::new(27.0,19.0)),9.5)}
            Ctl::FocusPlus0=>{if page!=1 || self.subpage!=Some(1) {return None;} (Rect::from_min_size(Pos2::new(255.0,53.0),Vec2::new(27.0,19.0)),9.5)}
            Ctl::FocusMinus1=>{if page!=1 || self.subpage!=Some(1) {return None;} (Rect::from_min_size(Pos2::new(131.0,76.0),Vec2::new(27.0,19.0)),9.5)}
            Ctl::FocusPlus1=>{if page!=1 || self.subpage!=Some(1) {return None;} (Rect::from_min_size(Pos2::new(255.0,76.0),Vec2::new(27.0,19.0)),9.5)}
            // 健康提醒页：设置按钮两Mode共用，主按钮按当前模式只发布一个。
            Ctl::HealthSettings=>{
                if page!=2 || self.subpage.is_some() {return None;}
                (Rect::from_min_size(Pos2::new(111.0,98.0),Vec2::new(66.0,25.0)),12.5)
            }
            Ctl::WaterDrink=>{
                if page!=2 || self.subpage.is_some() || self.sit_mode {return None;}
                (Rect::from_min_size(Pos2::new(43.0,98.0),Vec2::new(62.0,25.0)),12.5)
            }
            Ctl::SitStand=>{
                if page!=2 || self.subpage.is_some() || !self.sit_mode {return None;}
                (Rect::from_min_size(Pos2::new(43.0,98.0),Vec2::new(62.0,25.0)),12.5)
            }
            // 待办页两个主按钮。
            Ctl::TodoAdd=>{
                if page!=4 || self.subpage.is_some() {return None;}
                (Rect::from_min_size(Pos2::new(41.0,96.0),Vec2::new(74.0,26.0)),13.0)
            }
            Ctl::TodoEdit=>{
                if page!=4 || self.subpage.is_some() || self.todos.items.is_empty()
                    || self.adding || self.editing.is_some() {return None;}
                (Rect::from_min_size(Pos2::new(121.0,96.0),Vec2::new(68.0,26.0)),13.0)
            }
            // 上游 v0.6.70：置物架/剪贴板分栏是静态选中填充，不做滑动透镜。
            Ctl::ShelfTabBar | Ctl::ShelfTab => return None,
            // 天气页「日出 / 日落」入口卡：第四张 stat_tile，300,77 起 84×34 圆角 9
            // （与 weather_ui::paint_forecast 的 tx[1] 同源）。展开日照视图后预报页
            // 整块淡出，透镜也跟着撤掉，否则会有一块空玻璃压在日照视图上。
            Ctl::WeatherSolar=>{
                if page!=WEATHER_PAGE || self.subpage.is_some() || self.weather.solar_open {return None;}
                (Rect::from_min_size(Pos2::new(300.0,77.0),Vec2::new(84.0,34.0)),9.0)
            }
            // 日照视图顶部的「返回天气」胶囊（weather_ui::paint_sun_times 同一套坐标）。
            // 只在日照视图展开时存在，收起后不留空透镜。
            Ctl::WeatherBack=>{
                if page!=WEATHER_PAGE || self.subpage.is_some() || !self.weather.solar_open {return None;}
                (Rect::from_min_size(Pos2::new(34.0,37.0),Vec2::new(76.0,19.0)),9.5)
            }
        })
    }

    /// 翻页箭头只在可见页 ≥ 2 时画（见 `nav()`）。
    fn nav_shown(&self)->bool{
        self.settings.page_order.iter().zip(self.settings.visible_pages.iter()).filter(|(_,on)|**on).count()>=2
    }

    /// 指针是不是正按在这块矩形上。用真实指针位置算，而不是 egui 的 response ——
    /// GPU pass 在页面绘制**之前**跑，那时候 response 还不存在。
    fn pointer_down_on(&self,rect:Rect,env:&Env)->bool{
        self.ctl_down && env.cursor.is_some_and(|p|rect.contains(p))
    }

    /// 控件的绘制缩放：入场 + 按压。
    ///
    /// 两个幅度都压在 6% 的文字死区内（入场 0.94→1.00、按压 +4%），所以控件里的
    /// 文字全程保持原生字号、不做位图重采样——按 Apple/M3 的分档，缩放属于空间层，
    /// 文字属于内容层，内容层不该跟着重栅格化（Flutter #162949 就是同一类抖）。
    /// 更大的入场幅度（旧版 0.82）会把 9pt 的字一路拉大 18%，看起来就是文字上下抖。
    pub(crate) fn ctl_scale(&self,ctl:Ctl)->f32{
        let i=ctl.idx();
        let sk=self.settings.liquid_spring.clamp(0.2,3.0);
        let appear=0.94+0.06*self.ctl_appear[i].pos.clamp(0.0,1.15);
        // 刚度倍率只加快回弹，不突破 6% 文字死区（默认 2.0 时原始 4%×2=8% 会抖字）。
        let press=(CTL_PRESS_SCALE*sk*self.ctl_press[i].pos.clamp(0.0,1.3)).min(0.055);
        if ctl==Ctl::Seek {return appear*(1.0+press*0.5);}
        appear*(1.0+press)
    }

    pub(crate) fn ctl_on_gpu(&self,ctl:Ctl)->bool{!self.old_page_render && self.ctl_gpu[ctl.idx()]}

    /// 岛内控件玻璃：页内局部矩形 + 圆角 + 放大/折射倍数，**按绘制顺序**给
    /// （靠后的压在前面的上面，`pick_ctl` 命中即覆盖）。
    ///
    /// 小控件也走真折射（每块控件一个矩形 + 自己的参数）：30~40 点的圆片同样是一块透镜，
    /// 只是折射位移要按短边收（见 `Ctl::refract`），否则整片采到几十像素外的壁纸。
    ///
    /// 翻页过渡：页内容控件（媒体圆片、进度条圆钮、专注/休息分段）随新页内容
    /// 平移 `page_slide_tx()`，透镜跟图标逐像素对齐。齿轮和翻页箭头是全局 chrome
    /// （body()/nav() 直接画，不参与滑移），保持原位。
    pub(crate) fn glass_controls(&self,origin:Pos2)->Vec<crate::gpu_glass::Ctl>{
        if !self.ctl_glass_ready_for_controls() {return Vec::new();}
        let e=self.page_e();
        let in_tx=self.page_from!=self.page && e<PAGE_TURN_DURATION;
        let old_a=if in_tx {
            Self::page_slide_alpha(self.page_from_elapsed)*(1.0-smoothstep(0.0,0.16,e))
        }else{0.0};
        let new_a=if in_tx {Self::page_slide_alpha(e)}else{1.0};
        // 日程编辑器整页替换 panel_body（不走 in_tx 的内容滑移），透镜保持原位；
        // 只在真正的翻页过渡里跟随 page_slide_tx()。
        let tx=if self.calendar.draft.is_none() {self.page_slide_tx()}else{0.0};
        let mut out=Vec::new();
        let push=|out:&mut Vec<crate::gpu_glass::Ctl>,ctl:Ctl,rect:Rect,radius:f32,alpha:f32,shift:f32|{
            if alpha<=0.001 {return;}
            let s=self.ctl_scale(ctl);
            let short=rect.width().min(rect.height());
            // 圆钮的放大镜倍数跟拖动弹簧走：未拖 mag=1（浅玻璃胶囊）、拖动 1.9
            //（标准），与胶囊尺寸的 ×(1+0.9·sp) 同步。
            let mag=if ctl==Ctl::Seek {1.0+0.9*self.seek_drag.pos.clamp(0.0,1.0)}else{ctl.mag()};
            // 「＋ 新增」画在 header 上，和其它全局 chrome 一样不跟正文滑。
            let rect=if shift!=0.0 && !matches!(ctl,Ctl::Gear|Ctl::NavL|Ctl::NavR|Ctl::CalAdd) {
                rect.translate(egui::vec2(shift,0.0))
            }else{rect};
            // 材质样式: 分栏容器高斯模糊磨砂(1，不压暗)、指示器提亮(2)，其余普通(0)。
            let style=match ctl {
                Ctl::ShelfTabBar=>1, Ctl::ShelfTab=>2,
                Ctl::WaterDrink=>3, Ctl::SitStand=>4,
                _=>0,
            };
            out.push(crate::gpu_glass::Ctl {
                rect:Rect::from_center_size(rect.center(),rect.size()*s).translate(origin.to_vec2()),
                radius:radius*s,
                mag,
                // 短边相对原歌词卡（78px）缩放：27px 圆片 → 0.39，20px 胶囊 → 0.30。
                refract:(short/70.0).clamp(0.30,1.0),
                style,
                alpha,
            });
        };
        for ctl in Ctl::ALL {
            // 齿轮/翻页箭头是全局 chrome，不随页内容滑移；只发布一次并保持不透明，
            // 否则旧页 alpha 淡出与新页 alpha 淡入会在同一位置互相覆盖，抖一下。
            let global=matches!(ctl,Ctl::Gear|Ctl::NavL|Ctl::NavR);
            if global {
                if self.ctl_gpu[ctl.idx()] {
                    if let Some((rect,radius))=self.ctl_geom(ctl) {
                        push(&mut out,ctl,rect,radius,1.0,0.0);
                    }
                }
                continue;
            }
            // 翻页旧页：按 page_from 取几何，透明度跟随旧页淡出；
            // 新页：按当前页取几何，透明度跟随新页滑入。两套透镜同时发布。
            // 旧页分支有意不看 ctl_gpu：ctl_gpu 按「当前页」的 ctl_geom 算，
            // 旧页控件在新页几何里是 None（会被置 false），看它就会漏掉整张旧页。
            // 真正的判据是下面的 ctl_geom_for(ctl, page_from) 是否为 Some —— 它
            // 同时检查了 calendar.draft / mail.open_uid 等当前状态，编辑器或详情页
            // 已经替换正文时旧页控件同样不会发布，不会留下空玻璃。
            if in_tx && old_a>0.001 {
                if let Some((rect,radius))=self.ctl_geom_for(ctl,self.page_from) {
                    push(&mut out,ctl,rect,radius,old_a,self.page_from_offset);
                }
            }
            if !self.ctl_gpu[ctl.idx()] {continue;}
            if let Some((rect,radius))=self.ctl_geom(ctl) {
                let alpha=if in_tx {new_a}else{1.0};
                push(&mut out,ctl,rect,radius,alpha,tx);
            }
        }
        // 融球水滴由 shader 的 meta/meta2 uniform 直接画（见 paint_gpu_glass），
        // 不再作为控件透镜注入——否则和融球形状双层。
        out
    }

    /// 当前皮肤是不是「液态玻璃」：只有它用玻璃控件（其他皮肤没有折射层，
    /// 半透明玻璃片会露出后面的壁纸，反而更脏）。
    pub(crate) fn glassy(&self)->bool{self.settings.skin==model::Skin::Liquid}

    /// 是不是正在「液态玻璃配置」弹窗里调参。
    /// 参数已搬进独立弹窗，鼠标停在弹窗上时岛仔的悬停状态机收不到事件，
    /// 默认会收成一颗胶囊 —— 滑杆拖了半天，折射/色散/白边的变化根本看不见。
    /// 所以弹窗开着时由 `morph` 单独接管形态：按弹窗里的「预览形态」固定成
    /// 展开态（默认）或收起态，方便对比两种形态下的玻璃效果；关掉弹窗即恢复
    /// 普通悬停。配置块在「外观」页（`SETTINGS_TAB_APPEARANCE`），离开该页或
    /// 关掉设置窗就不算调参。
    pub(crate) fn liquid_tuning(&self)->bool{
        self.settings_open && self.settings_tab==crate::extras::SETTINGS_TAB_APPEARANCE && self.glassy() && !self.hover_lock && self.liquid_cfg_open
    }

    /// 液态玻璃试验皮肤：有 wgpu 设备时挂自定义 GPU pass 画物理折射，
    /// glow 后端（默认）下退回一层深色玻璃，保证功能不受影响。
    fn paint_gpu_glass(&self,_painter:&egui::Painter,rect:Rect,flare:f32,flare_h:f32,radius:f32,origin:Pos2){
        // Liquid glass optics are drawn by the HLSL layer in the D3D11 render loop,
        // BEFORE egui (see d3d11::runtime). Publish the real island geometry so the
        // shader refracts exactly this rect; keep this body nearly transparent so the
        // refracted desktop shows through, only the rim keeps the silhouette.
        let pointer=self.cursor_win.unwrap_or_else(||rect.center());
        // 刘海/胶囊由设置决定；shader 的 notch.z 控制走 notch_sdf 还是圆角矩形 SDF。
        // flare/flare_h 已在 paint_body 里按展开进度插值，迁移时漏传导致一直只有胶囊。
        let is_notch=self.settings.island_shape!=model::IslandShape::Pill;
        crate::gpu_glass::set_shape(flare,flare_h,is_notch);
        crate::gpu_glass::set_body(rect,radius,(pointer.x,pointer.y),self.liquid_k);
        // 岛内控件玻璃透镜：把本帧控件几何发布给 D3D11 渲染循环（crect/cprm）。
        // glass_controls 已含展开入场弹簧 ctl_scale —— 白边会随展开连续变细，
        // 而不是像旧迁移版那样透镜整层缺失、只剩 egui 边框突然消失。
        crate::gpu_glass::set_controls(&self.glass_controls(origin));
        // 融球水滴搜索：把弹簧几何写进 shader uniform。中心/半宽高是面板局部逻辑点，
        // 加上 content_origin 换成窗口内逻辑点（runtime 再 ×ppp）。锚点=面板上沿 y=8。
        // 只在剪贴板页、水滴成形/缩回途中打开开关。
        let mb_on = self.page == 3 && self.shelf_tab == 1
            && (self.liquid_search_state == 2 || self.liquid_search_state == 3)
            && self.ls_bx.pos > 3.0 && self.ls_by.pos > 3.0;
        crate::gpu_glass_stub::set_metaball(
            self.ls_cx.pos + origin.x, self.ls_cy.pos + origin.y,
            self.ls_bx.pos, self.ls_by.pos,
            self.ls_k.pos, 8.0 + origin.y, mb_on,
        );
        // 液态玻璃的本体完全由 HLSL pass 绘制（折射 + 色散 + 白边 rim + 投影）。
        // 迁移时这里曾多画一笔 alpha=20 的 rect_filled 圆角矩形兜底底色：
        // 它和 shader 的 notch_sdf 刘海是两种形状，叠在一起会在刘海外露出一圈
        // 「浅胶囊」轮廓。shader 已画完整玻璃，这笔纯属残留，已去除。
    }

    /// 悬浮云主体：轮廓交给 `RectShape` 的精确圆角，流动颜色做成一张固定尺寸的小纹理。
    ///
    /// 固定 160×80，避免展开动画里尺寸每帧变化导致纹理反复重新分配；
    /// 光晕尺度是 152×100 逻辑点，双线性插值完全够用，看不出采样痕迹。
    fn paint_fluid_pill(&mut self,painter:&egui::Painter,rect:Rect,radius:f32){
        const TEX_W:usize=160;
        const TEX_H:usize=80;
        let w=rect.width().max(1.0);
        let h=rect.height().max(1.0);
        let expand=self.progress().clamp(0.0,1.0);
        let (tint,glow,glow_a,seek_xy,seek_a)=self.fluid.render_state();
        let state=(w,h,expand,tint,glow,glow_a,seek_xy,seek_a);
        let options=egui::TextureOptions::LINEAR;
        // 静止态（尺寸/进度/取色/光晕/追光都没变）直接复用纹理，跳过每帧
        // 12800 次 compose（含 powf/exp）与 50KB 分配 + 上传；动画期间仍逐帧重算。
        if self.fluid_tex_state.as_ref()!=Some(&state) || self.fluid_tex.is_none() {
            let mut image=egui::ColorImage::new([TEX_W,TEX_H], vec![Color32::TRANSPARENT; TEX_W * TEX_H]);
            let tint_here=tint;
            for row in 0..TEX_H {
                let py=h*(row as f32+0.5)/TEX_H as f32;
                for col in 0..TEX_W {
                    let px=w*(col as f32+0.5)/TEX_W as f32;
                    image.pixels_mut()[row*TEX_W+col]=self.fluid.compose_with(px,py,w,h,expand,tint_here,glow,glow_a,seek_xy,seek_a);
                }
            }
            let handle=self.fluid_tex.get_or_insert_with(||{
                painter.ctx().load_texture("daozai-fluid",image.clone(),options)
            });
            handle.set(image,options);
            self.fluid_tex_state=Some(state);
        }
        let handle=self.fluid_tex.as_ref().expect("fluid texture initialized above");
        let radius=radius.min(rect.height().min(rect.width())*0.5);
        let uv=Rect::from_min_max(Pos2::ZERO,Pos2::new(1.0,1.0));
        painter.add(egui::epaint::RectShape::filled(rect,radius,Color32::WHITE).with_texture(handle.id(),uv));
    }

    /// 拿起时沿岛体轮廓的一圈柔光：外圈宽而淡，内圈细而亮。
    fn paint_lift_halo(&self,painter:&egui::Painter,rect:Rect,flare:f32,flare_h:f32,radius:f32,amount:f32) {
        if rect.width()<10.0 || rect.height()<10.0 {return;}
        let pill=self.settings.island_shape==model::IslandShape::Pill;
        let dock=self.dock();
        for (grow,width,alpha) in [(2.0f32,4.0f32,22.0f32),(0.5,1.2,90.0)] {
            let stroke=egui::Stroke::new(width,Color32::from_white_alpha((alpha*amount) as u8));
            let edge=rect.expand(grow);
            if pill {
                let r=radius.min(rect.height().min(rect.width())*0.5)+grow;
                painter.rect_stroke(edge,r,stroke,egui::StrokeKind::Middle);
            } else if dock.is_side() {
                painter.add(egui::Shape::line(shape::outline_docked(edge,dock,flare,flare_h,radius+grow),stroke));
            } else {
                painter.add(egui::Shape::line(shape::outline(edge,flare,flare_h,radius+grow),stroke));
            }
        }
    }

    /// 拖动接近居中时由岛体轮廓和一根中轴细线提示，不用文字：
    /// 越靠近居中，轮廓浮出越清晰的淡白描边，屏幕中轴细线与岛体中心刻度逐渐重合；
    /// 吸住瞬间描边和细线一起转为绿色、一道亮光从中心沿轮廓向两端扫开，停在中间期间绿边缓慢呼吸。
    /// 返回需要留在窗口区域内的范围。
    fn paint_center_rim(&self,painter:&egui::Painter,body:Rect,panel:Rect,flare:f32,flare_h:f32,radius:f32,screen:Option<Rect>)->Option<Rect> {
        let sweep=((self.t-self.center_lock_at)/CENTER_SWEEP) as f32;
        let sweeping=(0.0..1.0).contains(&sweep);
        let vis=self.center_guide;
        if (vis<0.004 && !sweeping) || body.width()<10.0 || body.height()<10.0 {return None;}
        let dock=self.dock();
        let side=dock.is_side();
        let along=if side {Vec2::Y}else{Vec2::X};
        let pill=self.settings.island_shape==model::IslandShape::Pill;
        let outline=|grow:f32| if pill {round_rect_points(body.expand(grow),radius+grow)}
            else if side {shape::outline_docked(body.expand(grow),dock,flare,flare_h,radius+grow)}
            else {shape::outline(body.expand(grow),flare,flare_h,radius+grow)};
        // 颜色即状态：接近时中性白，吸住后过渡为绿色。
        let tint=|mix:f32,alpha:f32| {
            let c=|w:f32,a:f32|(lerp(w,a,mix)) as u8;
            Color32::from_rgba_unmultiplied(c(255.0,CENTER_TINT.0),c(255.0,CENTER_TINT.1),c(255.0,CENTER_TINT.2),(alpha.clamp(0.0,1.0)*255.0) as u8)
        };
        let lock=self.center_lock_a;
        let points=outline(0.5);
        if vis>0.004 {
            // 停在中间时绿边以 1.6 秒为周期缓慢呼吸，持续表明「就在中间」。
            let breathe=0.5+0.5*((self.t*std::f64::consts::TAU/1.6).sin() as f32);
            let strength=vis*lerp(0.32,lerp(0.78,1.0,breathe),lock);
            if lock>0.01 {painter.add(egui::Shape::line(outline(2.0),egui::Stroke::new(5.0_f32,tint(1.0,0.22*strength*lock))));}
            painter.add(egui::Shape::line(points.clone(),egui::Stroke::new(lerp(1.0,1.6,lock),tint(lock,0.95*strength))));
        }
        let mut bounds=body.expand(8.0);
        // 中轴细线：屏幕中轴一条向外渐隐的细线，岛体中心一截短刻度，两者重合即居中；吸住后细线同样转绿。
        // 细线画在桌面上，底色未知：彩芯加淡黑描边，深浅壁纸都看得清。
        if let Some(screen)=screen.filter(|_|vis>0.004) {
            let travel=if side {screen.height()/2.0-crate::side_dock::SIDE_HALF_EXTENT}else{screen.width()/2.0-crate::display_layout::ISLAND_HALF_EXTENT}.max(0.0);
            // 屏幕中轴相对岛体中心的位置（与窗口跟随同源，不会差一帧）。
            let off=self.placement_offset()*travel;
            let (out,edge)=match dock {
                model::Dock::Bottom=>(-Vec2::Y,panel.center_top()),
                model::Dock::Top=>(Vec2::Y,Pos2::new(panel.center().x,panel.bottom())),
                model::Dock::Left=>(Vec2::X,Pos2::new(panel.right(),panel.center().y)),
                model::Dock::Right=>(-Vec2::X,Pos2::new(panel.left(),panel.center().y)),
            };
            let start=edge+out*6.0;
            let axis=start-along*off;
            let length=lerp(24.0,32.0,lock);
            let line=|from:Pos2,len:f32,strength:f32,width:f32,mix:f32| {
                const N:usize=12;
                for i in 0..N {
                    let (a,b)=(i as f32/N as f32,(i+1) as f32/N as f32);
                    let fade=(1.0-(a+b)*0.5).powf(1.3)*strength;
                    if fade<0.004 {continue;}
                    let (p,q)=(from+out*len*a,from+out*len*b);
                    painter.line_segment([p,q],egui::Stroke::new(width+2.0,Color32::from_black_alpha((40.0*fade) as u8)));
                    if mix>0.01 {painter.line_segment([p,q],egui::Stroke::new(width+3.0,tint(1.0,0.10*fade*mix)));}
                    painter.line_segment([p,q],egui::Stroke::new(width,tint(mix,0.80*fade)));
                }
            };
            // 细线只做辅助：比描边更短更淡，吸住后也只转成偏浅的绿。
            line(axis,length,vis*lerp(0.40,0.70,lock),lerp(1.0,1.3,lock),lock*0.7);
            if off.abs()>0.5 {line(start,8.0,vis*0.65*(1.0-lock),1.0,0.0);}
            bounds=bounds.union(Rect::from_two_pos(start,axis+out*length).expand(6.0));
        }
        // 扫光：吸住瞬间从岛体中心沿轮廓向两端对称扫开，扫到两端时淡尽。
        if sweeping {
            let half=if side {body.height()}else{body.width()}*0.5;
            let front=anim::ease_out_cubic(sweep)*(half+12.0);
            let fade=(1.0-sweep).powf(1.2);
            let mid=body.center();
            for pair in points.windows(2) {
                let m=pair[0]+(pair[1]-pair[0])*0.5;
                let d=(m-mid).dot(along).abs();
                let g=(-((d-front)/18.0).powi(2)).exp()*fade;
                if g<0.01 {continue;}
                painter.line_segment([pair[0],pair[1]],egui::Stroke::new(6.0_f32,tint(1.0,0.30*g)));
                painter.line_segment([pair[0],pair[1]],egui::Stroke::new(1.8_f32,tint(0.45,0.95*g)));
            }
        }
        Some(bounds)
    }

    /// 拖动中和落位期间窗口使用的位置（-1 … 1，不取整）；其余时候就是保存的位置。
    pub fn placement_offset(&self)->f32 {
        let limit=model::ISLAND_OFFSET_MAX as f32;
        self.drag_glide.map_or(self.settings.island_offset_ratio(),|g|(g.pos/limit).clamp(-1.0,1.0))
    }

    /// 拿起与速度拉伸带来的外形缩放：(宽, 高)。
    fn drag_scale(&self)->(f32,f32) {
        let lift=self.drag_lift.pos.max(0.0);let stretch=self.drag_stretch.pos.max(0.0);
        let along=1.0+LIFT_SCALE.0*lift+stretch;
        let arrival=1.0-smoothstep(0.0,0.12,(self.t-self.crossed_at) as f32);
        let across=1.0+LIFT_SCALE.1*lift-stretch*0.5+0.06*arrival;
        if self.side() {(across,along)}else{(along,across)}
    }

    /// 悬停状态机：意图缓冲 → 弹簧展开 → 离开延迟 → 临界阻尼收起；全程可打断。
    /// 按当前配置的动效启动展开；「瞬时」直接到位，不跑形变。
    fn tune_open(&mut self,target_w:f32,target_h:f32){
        if let Some(t)=self.settings.open_anim.tuning() {
            self.w.tune(t.open_w.0,t.open_w.1);
            self.h.tune(t.open_h.0,t.open_h.1);
            self.w.target=target_w;self.h.target=target_h;
        } else {
            self.w.snap(target_w);self.h.snap(target_h);
        }
    }
    /// 按当前配置的动效收起；「瞬时」直接到位。
    fn tune_close(&mut self,bw:f32,bh:f32){
        if let Some(t)=self.settings.open_anim.tuning() {
            self.w.tune(t.close.0,t.close.1);
            self.h.tune(t.close.0,t.close.1);
            self.w.target=bw;self.h.target=bh;
        } else {
            self.w.snap(bw);self.h.snap(bh);
        }
    }

    fn morph(&mut self, want: bool, inside: bool, t: f64, dt: f32) {
        let (bw, bh) = self.base_size();
        let tuning=self.settings.open_anim.tuning();
        let instant=tuning.is_none();
        // 非展开态每帧都会重新 tune，所以这里也要用配置里的收起参数，
        // 否则 `tune_close` 设置的参数只在切换那一帧有效。
        let close=tuning.map(|t|t.close).unwrap_or(CLOSE);
        if self.position_drag.is_some() {
            // 拿起后面板快速收成常驻形态；放大效果由 `drag_scale` 叠加在外形上。
            self.open=false;
            self.hover_lock=true;
            self.hover_since=None;
            self.leave_since=None;
            self.forced_open_until=0.0;
            self.music_volume_open=false;
            self.w.tune(close.0, close.1);
            self.h.tune(close.0, close.1);
            self.w.target=bw;
            self.h.target=bh;
        } else if self.liquid_tuning() {
            // 调液态玻璃参数时按「预览形态」固定收起/展开（见 `liquid_tuning`）。
            // 不走 hover_since/leave_since 缓冲 —— 那是给鼠标划过的，这里没有鼠标，
            // 一切换形态就该按当前动效直接到位，看清该形态下的玻璃效果。
            self.hover_since=None;
            self.leave_since=None;
            if self.liquid_preview_collapsed {
                // 收起态预览：收回胶囊常驻形态（与正常收起一致，清掉媒体浮层/编辑态）。
                if self.open {
                    self.open=false;
                    self.music_volume_open=false;
                    self.tune_close(bw,bh);
                    self.cancel_edit();
                    self.confirm_clear=None;
                } else {
                    self.w.tune(close.0,close.1);
                    self.h.tune(close.0,close.1);
                    self.w.target=bw;
                    self.h.target=bh;
                }
            } else if !self.open {
                // 展开态预览（默认）：强制展开。
                self.open=true;
                let target_h=self.expanded_height();
                self.tune_open(PW,target_h);
                if !instant {
                    // 和拖入一致：给一点初速度，形变/折射增强能在 30 ms 内出现，
                    // 正好让人看到「展开时边缘被拉了一下」。
                    self.w.vel=self.w.vel.max(600.0);
                    self.h.vel=self.h.vel.max(260.0);
                }
            }
        } else if want {
           self.leave_since = None;
            let since = *self.hover_since.get_or_insert(t);
            let delay=hover_delay_secs(self.settings.hover_delay_ms,self.effective_minimal());
            let swell=self.settings.hover_delay_ms>=SWELL_MIN_MS && !instant;
            if !self.open && (self.drag_hot || t - since >= delay) {
                self.open = true;
                let target_h=self.expanded_height();
                self.tune_open(PW,target_h);
                if !instant && self.drag_hot {
                    // 拖入不等缓冲，直接给一点初速度，30 ms 内就能看到形变
                    self.w.vel = self.w.vel.max(600.0);
                    self.h.vel = self.h.vel.max(260.0);
                }
            } else if !self.open {
                if swell {
                    self.w.tune(SWELL_K.0, SWELL_K.1);
                    self.h.tune(SWELL_K.0, SWELL_K.1);
                    // 悬停时轻微胀大：厚度方向胀得多一点（侧边停靠时厚度是宽度）。
                    let (sw,sh)=if self.side(){(SWELL.1,SWELL.0)}else{SWELL};
                    self.w.target = bw * sw;
                    self.h.target = bh * sh;
                } else {
                    // 短等待（或瞬时动效）：保持静止，到点直接用同一条弹簧展开，
                    // 不会出现「鼓一半被拉走」的接力感。
                    self.w.tune(close.0, close.1);
                    self.h.tune(close.0, close.1);
                    self.w.target = bw;
                    self.h.target = bh;
                }
            }
        } else {
            self.hover_since = None;
            if self.open {
                let since = *self.leave_since.get_or_insert(t);
                if t - since >= LEAVE_DELAY {
                    self.open = false;
                    self.music_volume_open=false;
                    self.leave_since = None;
                    self.tune_close(bw,bh);
                    self.cancel_edit();
                    self.confirm_clear = None;
                }
            } else {
                self.w.tune(close.0, close.1);
                self.h.tune(close.0, close.1);
                self.w.target = bw;
                self.h.target = bh;
            }
        }
        let _ = inside;
        self.page_height.target=self.expanded_height();
        if self.open {self.h.target=self.page_height.target;}
        self.page_height.step(dt);
        let (prev_w,prev_h)=(self.w.pos,self.h.pos);
        self.w.step(dt);
        self.h.step(dt);
        // 上游 5b3d375：常驻条比展开面板还宽时（如综合监测），宽高各走弹簧会出现
        // 又宽又高的空黑框。宽度改为跟随高度进度一次过渡，收起时反过来。
        if !self.side() && self.position_drag.is_none() && bw > PW + 1.0 {
            let full = self.expanded_height();
            let start = bh * SWELL.1;
            let from = if self.open {bw * SWELL.0} else {bw};
            if self.open || self.h.pos > start + 0.5 {
                let k = ((self.h.pos - start) / (full - start).max(1.0)).clamp(0.0, 1.0);
                let ease = 1.0 - (1.0 - k) * (1.0 - k);
                self.w.pos = lerp(from, PW, ease);
                self.w.vel = 0.0;
                self.w.target = if self.open {PW} else {bw};
            }
        }
        // 仅在从外侧越过目标时收住，扩展提示条时不强制跳到目标宽度。
        if !self.open {
            if prev_w>=bw && self.w.pos<bw {self.w.snap(bw);}
            if prev_h>=bh && self.h.pos<bh {self.h.snap(bh);}
        }
        for d in &mut self.dots {
            d.step(dt);
        }
        // [daozai-custom] status_dots 之前只设 target 从不 step，插件页的当前点
        // pos 永远停在 4，切过去不会像内置页那样拉长。
        for d in &mut self.status_dots {
            d.step(dt);
        }
    }

    // ---------------------------------------------------------------
    // 顶栏：电池 + 日期 + 时钟。药丸里的电池与时钟会「飞」到顶栏位置（共享元素过渡）。
    // ---------------------------------------------------------------
    /// 降级圆环的固定宽度。实际形态由 `status_render_modes()` 按宽度判定。
    pub(crate) const STATUS_RING_W: f32 = 24.0;
    fn shared_header(&mut self, base: &Card, cx: f32, p: f32, reveal: f32, env: &Env, resident_day: Option<&ResidentDay>) {
        let local_cx = cx - base.origin.x;
        let fit=self.resident_fit();
        let fitted=base.scaled(local_cx,15.0,lerp(fit,1.0,p));
        let base=&fitted;
        let lyric=self.island_lyric().map(|(index,_)|index);
        let lyric_alpha=if self.island_lyrics_active() {1.0-smoothstep(0.0,0.35,p)}else{0.0};
        // 提前算好，歌词接管胶囊时也要用它把手机电量留在左侧。
        let resident_battery=self.battery_visible();
        if let Some(galley)=self.island_lyric_layout.clone().filter(|_|lyric_alpha>0.003) {
            let c=base.faded(lyric_alpha);
            let content_width=self.lyric_bar_width()-self.lyric_focus_space();
            let width=self.w.pos.max(content_width);
            let left=local_cx-width/2.0;
            let center_y=BAR_H/2.0;
            // 有手机电量时把封面右移，给最左侧的常驻电量环让出位置。
            let art_left=left+if resident_battery {36.0}else{12.0};
            if let Some((texture,_,_))=&self.music_artwork {
                let [width,height]=texture.resolution();
                let uv_size=if width>height {egui::vec2(height as f32/width as f32,1.0)}else{egui::vec2(1.0,width as f32/height as f32)};
                let uv=Rect::from_center_size(Pos2::new(0.5,0.5),uv_size);
                c.painter.add(egui::epaint::RectShape::filled(c.rect(art_left,center_y-10.0,20.0,20.0),5.0*c.s,Color32::WHITE).with_texture(texture.id(),uv));
            } else {
                c.fill(art_left,center_y-10.0,20.0,20.0,5.0,theme::CARD);
                paint::note(&c,art_left+10.0,center_y,13.0,theme::WHITE);
            }
            let index=lyric.unwrap_or(0);
            let id=egui::Id::unique("island-lyric-line");
            if !self.ly.island_animation_started {
                c.ui.ctx().animate_value_with_time(id,index as f32,0.0);
                self.ly.island_animation_started=true;
            }
            let shown=c.ui.ctx().animate_value_with_time(id,index as f32,0.18);
            let fade=1.0-(index as f32-shown).abs().min(1.0);
            // 歌词通道以岛体中心（吸附时的屏幕中线）为基准居中：
            // galley 左对齐绘制，手动把中心补偿到 local_cx；左侧固定通道是硬边界，
            // 文字再长也不许盖住封面/宠物。测试构建沿用官方坐标。
            let text_w=galley.size().x/c.s;
            let lyric_left=match self.lyric_lane() {
                Some((_,text_left))=>{
                    // 歌词对齐「左侧图标右缘 → 播放条左缘」这段可用区的中点，
                    // 让左右空隙视觉相等。只对齐岛体中心(width/2)会因左侧图标占位
                    // 而让右边空出一大段。播放条中心在 content_width-21、宽约 15.6，
                    // 左缘取 content_width-29 留一点余量。
                    let gap_right=content_width-29.0;
                    let mid=(text_left+gap_right)/2.0;
                    // 右边界用播放条左缘（而非 LANE_RIGHT_PAD），否则中点被夹回去。
                    lyric_centered_left(mid,text_left,gap_right,text_w)
                },
                None=>content_width-LYRIC_BAR_W/2.0,
            };
            // 长歌词横向滚动：句首停留后匀速推进，到尾部停住，换句复位。
            let scroll_offset=self.island_lyric_scroll.map_or(0.0,|scroll|{
                let elapsed=(self.t-self.island_lyric_scroll_start).max(0.0) as f32;
                lyric_scroll_offset(elapsed,scroll.speed,scroll.overflow)/c.s
            });
            let position=c.pos(left+lyric_left-scroll_offset,center_y-galley.size().y/2.0+(1.0-fade)*3.0);
            // 兜底裁剪：超长或异常 galley 一律不许画进左侧固定通道。
            let lyric_c=match self.lyric_lane() {
                Some((_,text_left))=>c.clipped(left+text_left,0.0,(content_width-LANE_RIGHT_PAD-text_left).max(90.0),BAR_H),
                None=>c.clone(),
            };
            let ink=if lyric.is_some(){theme::WHITE}else{theme::GRAY};
            #[cfg(feature="sdk-js")]
            let styled=lyric.zip(self.ly.lyrics.as_ref()).zip(self.plugins.lyrics_surface(true))
                .map(|((i,lyrics),surface)|(i,lyrics,surface))
                .filter(|_| self.settings.island_lyric_style && !self.island_lyric_style_map.is_empty())
                .map(|(i,lyrics,surface)|{
                    crate::lyrics_style::draw(&lyric_c,position,galley.clone(),&self.island_lyric_style_map,
                        &lyrics.lines[i],self.lyric_position(),lyrics.line_end(i,self.player.now.duration as f32),
                        surface,ink,self.player.now.playing,true);
                }).is_some();
            #[cfg(not(feature="sdk-js"))]
            let styled=false;
            if !styled { lyric_c.painter.galley(position,galley,ink); }
            paint::playback_bars(&c,left+content_width-21.0,center_y,self.t,self.player.now.playing,theme::WHITE);
            if self.pomo.running {
                let alpha=smoothstep(0.88,1.0,(width-content_width)/self.lyric_focus_space());
                crate::focus_bar::draw(&c.faded(alpha),left+width-14.0-crate::focus_bar::LYRIC_WIDTH/2.0,center_y,self.t,&self.pomo,self.phase_secs(self.pomo.phase),true);
            }
        }
        if lyric_alpha>=0.997 {
            // 电量常驻：歌词完全接管胶囊时，仍在最左侧保留电量环（本机在左、手机在右）。
            if resident_battery {
                let content_width=self.lyric_bar_width()-self.lyric_focus_space();
                let width=self.w.pos.max(content_width);
                let left=local_cx-width/2.0;
                // 手机电量已迁至「无线设备」页，常驻栏只画本机电量。
                if let Some((pct,chg))=self.battery_rings().0 {
                    paint::battery(&base.faded(1.0),left+20.0,BAR_H/2.0,pct,chg,1.0);
                }
            }
            return;
        }
        let header=base.faded(1.0-lyric_alpha);
        let base=&header;
        let m = anim::ease_in_out(smoothstep(0.0, 0.85, p));
        let clock = self.settings.clock_text(&env.clock);
        let show_battery=resident_battery;
        let pc_ring=self.battery_rings().0;

        // 顶栏终点布局：[电池][日期][时钟] 作为一组整体居中
        let date_w = base.text_w(&env.date, size::DATE, W::Regular);
        let clock_w = paint::clock_width(base,&clock,size::CLOCK);
        let battery_space=if show_battery {24.0}else{0.0};
        let group = battery_space + date_w + 8.0 + clock_w;
        // 顶栏为图钉/右侧操作让位：直接过渡实际位移，避免等边界追上后再挤动文字。
        let (left,right,narrow)=match self.page {
            SHELF_PAGE=>(124.0,308.0-self.header_music_shift(),true),
            CALENDAR_PAGE=>(155.0,352.0-self.header_music_shift(),true),
            WEATHER_PAGE|QUOTA_PAGE=>(85.0,300.0-self.header_music_shift(),true),
            _=>(0.0,PW,false),
        };
        let ctx=base.ui.ctx();
        let target_fit=((right-left)/group).min(1.0);
        let target_x=(local_cx-group*target_fit/2.0+if show_battery {6.0}else{0.0}).min(right-group*target_fit).max(left);
        // 只有图钉让位的窄页需要平滑过渡；普通页保持即时布局，避免电量开关后
        // 单帧内动画未收敛、看起来像没有释放占位。
        let fit=if narrow {ctx.animate_value_with_time(egui::Id::unique("header-clock-fit"),target_fit,0.18)}else{target_fit};
        let gx=if narrow {ctx.animate_value_with_time(egui::Id::unique("header-clock-x"),target_x,0.18)}else{target_x};
        let hb = (gx + 8.5*fit, 18.6);
        let hd = gx + battery_space*fit;
        let hc = hd + (date_w + 8.0)*fit;
        // 药丸起点布局
        let has_music=self.player.now.is_island_media();
        let layout=self.resident.current();
        let pb=(local_cx+layout.x[bar::BATTERY].unwrap_or(0.0),15.0);
        let pcx=layout.x[bar::CLOCK].map_or(hc,|x|{
            let width=if resident_day.is_some(){layout.widths[bar::CLOCK]}else{
                paint::clock_width(base,&clock,size::PILL_CLOCK)
            };
            local_cx+x-width/2.0
        });

        if self.effective_minimal() && self.notification_bell().is_none() && p < 0.02 { return; }
        // 电池：位置/大小连续插值
        let bk = lerp(1.0, 0.8*fit, m);
        let bpos = (lerp(pb.0, hb.0, m), lerp(pb.1, hb.1, m));
        if show_battery {
            let alpha=lerp(layout.clearance(bar::BATTERY),1.0,m);
            if let Some((pct,chg))=pc_ring {paint::battery(&base.faded(alpha),bpos.0,bpos.1,pct,chg,bk);}
        }

        // 时钟：两个字号沿同一路径交叉淡化，避免逐帧换字号
        let cpos = (lerp(pcx, hc, m), lerp(21.0, 23.0, m));
        let clock_clearance=if resident_day.is_some(){layout.date_group_clearance()}else{layout.clearance(bar::CLOCK)};
        let a_pill = (1.0 - smoothstep(0.25, 0.6, m)) * clock_clearance;
        let a_head = smoothstep(0.35, 0.75, m);
        if self.settings.show_clock && a_pill > 0.0 {
            paint::clock(&base.faded(a_pill),cpos.0,cpos.1,&clock,size::PILL_CLOCK);
        }
        if a_head > 0.0 {
            paint::clock(&base.faded(a_head),cpos.0,cpos.1-0.5,&clock,size::CLOCK*fit);
        }
        // 日期随内容淡入，从药丸方向轻轻滑出
        if reveal > 0.0 {
            base.faded(reveal).text(hd + (1.0 - reveal) * 10.0, 22.5, &env.date, size::DATE*fit, W::Regular, Color32::from_rgb(210, 210, 214), H::Left);
        }
        if self.open && reveal>0.95 && p>0.98 && !self.is_editing() && !self.drag_hot {
            if let Some(screen)=env.screen {
                // 中间的日期时间区不占用两侧的新增、刷新和设置按钮。
                let left=hd.max(150.0).max(left);let right=(hc+clock_w*fit).min(303.0).min(right);
                if right>left {
                    // Windows 没有「抓手」光标，Grab 会变成四向箭头；保持普通箭头，改用岛体内的把手提示。
                    let response=base.hit_drag(left,4.0,right-left,26.0,"island-position").on_hover_text(crate::t!("app.drag_to_move"));
                    let (_,press)=base.hover_t(&response);
                    // 停留才显现：划过（< 0.3 s）什么都不出现；先露出把手，再慢慢浮起底色；按下立即到位，移开快速淡出。
                    let dwell=(if response.hovered() {self.t-*self.grip_hover_since.get_or_insert(self.t)}else{self.grip_hover_since=None;0.0}) as f32;
                    if response.hovered() && dwell<1.2 {base.ui.ctx().request_repaint();}
                    let ctx=base.ui.ctx();
                    let grip_in=ctx.animate_value_with_time(response.id.with("grip"),smoothstep(0.30,0.65,dwell),0.12);
                    let fill_in=ctx.animate_value_with_time(response.id.with("grip-fill"),smoothstep(0.50,1.00,dwell),0.12);
                    let (grip_in,fill_in)=(grip_in.max(press),fill_in.max(press));
                    if grip_in>0.003 {
                        let pad=6.0;
                        let (x,w)=(left-pad,right-left+pad*2.0);
                        if fill_in>0.003 {base.fill(x,5.0,w,26.0,13.0,Color32::from_white_alpha((fill_in*7.0+press*12.0) as u8));}
                        let grip=lerp(14.0,22.0,press)*lerp(0.5,1.0,grip_in);
                        base.fill(x+w/2.0-grip/2.0,7.5,grip,2.6,1.3,Color32::from_white_alpha((grip_in*60.0+press*60.0) as u8));
                    }
                    // 开始移动立即拿起；原地按住片刻也会拿起，先给反馈再移动。
                    let held=response.is_pointer_button_down_on() && base.ui.input(|i|i.pointer.primary_down() && i.pointer.press_start_time().is_some_and(|at|i.time-at>=LIFT_HOLD));
                    if response.is_pointer_button_down_on() {base.ui.ctx().request_repaint();}
                    if response.drag_started_by(egui::PointerButton::Primary) || held {
                        if let Some(start)=base.ui.input(|i|i.pointer.press_origin()) {self.start_position_drag(start,screen);}
                    }
                }
            }
        }
        if has_music && (p>0.1 || layout.x[bar::MUSIC].is_some()) {
            let x=lerp(local_cx+layout.x[bar::MUSIC].unwrap_or(0.0),367.0-self.header_music_shift(),m);
            let y=lerp(15.0,18.0,m);
            let video=self.video_page();
            if video {
                // 展开时淡出，让位给视频展开页；收起态才显示标题、来源和进度。
                let a=1.0-smoothstep(0.15,0.55,m);
                if a>0.01 {self.draw_video_pill(&base.faded(a),x,y);}
            } else {
                paint::playback_bars(base,x,y,self.t,self.player.now.playing,theme::WHITE);
            }
            // 收起态不注册命中区；已经停在音乐/视频页时也不需要「返回本页」热区，
            // 否则展开页右上角的标签/留白会被 show_page(0) 接管，强制展开 4 秒后再收起。
            if self.open && reveal>0.6 && self.page!=0 {
                let hit=if video {base.hit(x-VIDEO_HIT_W/2.0,y-14.0,VIDEO_HIT_W,34.0,"header-music")}
                        else {base.hit(x-13.0,y-14.0,26.0,28.0,"header-music")};
                if hit.on_hover_text(if self.settings.visible_pages[0]{
                        if video{"返回网页视频页"}else{"返回音乐播放页"}}else{"打开音乐设置"})
                    .on_hover_cursor(egui::CursorIcon::PointingHand).clicked(){self.show_page(0);}            }
        }
        let compact_alpha=1.0-smoothstep(0.0,0.22,p);
        // [daozai-custom] 对齐上游 v0.6.74：收起态在时钟后画常驻日期组。
        let date_alpha=compact_alpha*clock_clearance;
        if date_alpha>0.004 {
            if let Some(day)=resident_day {
                day.draw_after_clock(&base.faded(date_alpha),pcx,self.settings.show_clock.then_some(clock.as_str()));
            }
        }
        if !self.compact_notices()&&p<0.1 {
            if let (Some(at),Some(x))=(self.notification_bell(),layout.x[bar::BELL]){
                let x=local_cx+x;paint::bell(&base.scaled_static(x,14.0,1.2),x,14.0,theme::WHITE,paint::bell_swing(self.t-at));
                base.circle(x+4.0,9.5,2.0,Color32::from_rgb(255,72,72));
                if self.module_on(MAIL_PAGE)&&base.hit(x-14.0,3.0,28.0,25.0,"bell-mail").clicked(){self.show_page(MAIL_PAGE);}
            }
        }
        if compact_alpha>0.004 {
            let c=base.faded(compact_alpha);let c=if compact_alpha<0.8{c.ghost()}else{c};
            self.draw_quota_bar(&c,local_cx,&layout);
            if let Some(x)=layout.x[bar::PERFORMANCE] { self.performance_bar(&c,local_cx+x); }
            self.draw_wireless_bar(&c,local_cx,&layout);
            if let Some(x)=layout.x[bar::WEATHER] { self.draw_pill_weather(&c,local_cx+x,&layout); }
            #[cfg(feature="sdk-js")]
            {
                let theme = self.pinned_canvas_theme();
                let mut clicked = None;
                for (index, (slot, display)) in layout.pinned_slots().zip(&self.pinned_displays).enumerate() {
                    if let Some(x) = layout.x[slot] {
                        let x = local_cx + x;
                        let width = layout.widths[slot];
                        if c.live && c.rect(x - width / 2.0, 4.0, width, 22.0).intersect(c.painter.clip_rect()).is_positive() {
                            self.visible_plugin_pins.push(index);
                        }
                        let (click, repaint_after, animating) =
                            display.draw(&c, x, 15.0, width, false, theme);
                        self.pinned_frame.include(repaint_after, animating);
                        if let Some(primary) = click {
                            clicked = Some((display.plugin.clone(),primary));
                        }
                    }
                }
                if let Some((id,primary))=clicked { self.click_pinned(c.ui.ctx(),&id,primary); }
            }
        }
        if self.pomo.running && compact_alpha>0.004 {
            crate::focus_bar::draw(&base.faded(compact_alpha),local_cx+layout.x[bar::FOCUS].unwrap(),15.0,self.t,&self.pomo,self.phase_secs(self.pomo.phase),false);
        }
        // 状态总线：最多 3 条。每条都必须有图标——圆环画在中心，胶囊画在内部最前面。
        // 胶囊底色按显示顺序统一用淡色透明红/绿/蓝；状态色只留给进度条与进度环。
        if let Some(slot)=layout.status {
            if let Some(center)=layout.x[slot] {
                let statuses=self.statuses_for_render().to_vec();
                if compact_alpha>0.004 && !statuses.is_empty() {
                    let c=base.faded(compact_alpha);
                    let total=layout.widths[slot];
                    let mut x=local_cx+center-total/2.0;
                    // 形态与宽度都由预算决定：宽度够→胶囊，不够→降级圆环。
                    let (render_widths,render_rings)=Self::status_render_modes(&statuses,total);
                    for (idx,status) in statuses.iter().take(3).enumerate() {
                        let w=render_widths[idx];
                        let tone=crate::extras::status_color(&status.color);
                        // 暂停只改变进度环颜色；中心图标保持原来的色调。
                        let ring_tone=if status.paused {crate::extras::status_color("amber")}else{tone};
                        let progress=status.progress.filter(|v|v.is_finite())
                            .map(|v|v.clamp(0.0,1.0) as f32);
                        let icon_tex=if status.icon.is_empty() {None} else {
                            self.status_icons.borrow_mut()
                                .get(c.ui.ctx(),std::path::Path::new(&status.icon))
                                .and_then(|p|p.image)
                        };
                        let glyph=status.glyph();
                        let tip=if status.detail.is_empty() {status.text.clone()}
                            else {format!("{}\n{}",status.text,status.detail)};
                        if render_rings[idx] {
                            let cx=x+w/2.0;
                            let (cy,r,stroke)=(15.0,7.0,2.0);
                            c.ring(cx,cy,r,stroke,ring_tone);
                            if let Some(p)=progress.filter(|p|*p>0.0) {
                                let start=-std::f32::consts::FRAC_PI_2;
                                c.arc(cx,cy,r,start,start+std::f32::consts::TAU*p,stroke,ring_tone);
                            }
                            // 环中心恒是图标：外部贴图优先，否则用内建矢量图标。
                            if let Some(tex)=icon_tex {
                                let uv=Rect::from_min_max(Pos2::ZERO,Pos2::new(1.0,1.0));
                                c.painter.add(egui::epaint::RectShape::filled(
                                    c.rect(cx-5.0,cy-5.0,10.0,10.0),2.5*c.s,Color32::WHITE).with_texture(tex.id(),uv));
                            } else {
                                crate::paint::status_glyph(&c,glyph,cx,cy,9.0,ring_tone);
                            }
                            // 多任务计数挪到环外右下角，不再占住中心图标。
                            if let Some(n)=status.badge.filter(|n|*n>1) {
                                let (bx,by)=(cx+7.0,cy+7.0);
                                c.circle(bx,by,5.0,Color32::from_rgba_unmultiplied(24,27,33,230));
                                c.centered_text(bx,by,&n.to_string(),7.5,W::Bold,theme::WHITE,H::Center);
                            }
                            let hit=c.hit(x,5.0,w,20.0,("status-ring",status.key()));
                            let _=crate::quota_ui::bar_tooltip(hit,tip);
                        } else {
                            // 胶囊整体缩小 1/3：深色衬底保证浅色壁纸上白字可读，上面叠淡色透明底色。
                            let (cy,ch,cr)=(15.0,15.0,7.5);
                            let top=cy-ch/2.0;
                            let shade=if self.glassy() {
                                if self.liquid_k>0.5 {152u8}else{116u8}
                            } else {205u8};
                            c.fill(x,top,w,ch,cr,Color32::from_rgba_unmultiplied(24,27,33,shade));
                            c.fill(x,top,w,ch,cr,Self::status_chip_tint(idx));
                            if self.glassy() {crate::paint::glass_chip(&c,x,top,w,ch,cr,0.10);}
                            // 进度不再画底部细条，而是按百分比从左往右慢慢填满整颗胶囊。
                            if let Some(p)=progress.filter(|p|*p>0.0) {
                                let fillc=c.clipped(x,top,(w*p).max(1.0),ch);
                                fillc.fill(x,top,w,ch,cr,tone);
                            }
                            // 图标固定在胶囊内部最前面，后面才是内容；字号与笔画同步收细。
                            if let Some(tex)=icon_tex {
                                let uv=Rect::from_min_max(Pos2::ZERO,Pos2::new(1.0,1.0));
                                c.painter.add(egui::epaint::RectShape::filled(
                                    c.rect(x+4.0,cy-4.5,9.0,9.0),2.5*c.s,Color32::WHITE).with_texture(tex.id(),uv));
                            } else {
                                crate::paint::status_glyph(&c,glyph,x+8.5,cy,9.0,theme::WHITE);
                            }
                            let label=if status.id.starts_with("agent-") && !status.detail.is_empty() {
                                format!("{} · {}",status.text,status.detail)
                            } else {status.text.clone()};
                            let label=c.fit(&label,9.0,W::Regular,(w-18.0).max(14.0));
                            c.centered_text(x+15.0,cy,&label,9.0,W::Regular,theme::WHITE,H::Left);
                            let hit=c.hit(x,top,w,ch,("status-chip",status.key()));
                            let _=crate::quota_ui::bar_tooltip(hit,tip);
                        }
                        x+=w+6.0;
                    }
                }
            }        }
    }

    /// 常驻内容：顶部停靠走共享元素过渡（药丸里的电池、时钟飞到顶栏）；
    /// 左右停靠时竖排内容随展开淡出，顶栏随面板内容淡入。
    fn resident_header(&mut self, base: &Card, panel: Rect, cx: f32, p: f32, reveal: f32, env: &Env, resident_day: Option<&ResidentDay>) {
        if !self.side() {self.shared_header(base,cx,p,reveal,env,resident_day);return;}
        let bar_alpha=1.0-smoothstep(0.0,0.3,p);
        let minimal=self.effective_minimal()&&self.notification_bell().is_none();
        if bar_alpha>0.004 && !minimal {
            let c=base.shifted(panel.min.x-base.origin.x,panel.min.y-base.origin.y).faded(bar_alpha);
            let c=if bar_alpha<0.8 {c.ghost()} else {c};
            self.side_bar(&c,panel.width(),panel.height(),env,resident_day);
        }
        if reveal>0.004 {self.shared_header(&base.faded(reveal),base.origin.x+PW/2.0,1.0,reveal,env,resident_day);}
    }

    // ---------------------------------------------------------------
    // 面板主体：页标题 + 页面（带切页过渡）+ 翻页箭头 + 页码豆
    // ---------------------------------------------------------------
    fn panel_body(&mut self, c: &Card, env: &Env, cmds: &mut Vec<Cmd>) {
        let settings=c.hit(380.0,4.0,28.0,28.0,"page-settings").on_hover_text(format!("打开{}设置窗口",self.navigation_page_name(self.page)));
        let (hover,_press)=c.hover_t(&settings);
        // 齿轮：玻璃（上了 GPU 就由着色器画）+ 图标一起走弹簧缩放。
        let (gear_s, gear_gpu)=(self.ctl_scale(Ctl::Gear), self.ctl_on_gpu(Ctl::Gear));
        if self.glassy() {
            if !gear_gpu {paint::gpu_preview_disc(&c.scaled(394.0,18.0,gear_s),394.0,18.0,13.0,0.12+hover*0.72);}
        } else {
            c.circle(394.0,18.0,13.0,Color32::from_white_alpha((hover*24.0) as u8));
        }
        paint::gear(&c.scaled(394.0,18.0,0.8*gear_s),394.0,18.0,theme::WHITE);
        if settings.clicked(){self.open_page_settings(self.page);}
        if self.subpage==Some(self.page) {
            c.text(15.0,25.0,"‹",19.0,W::Bold,theme::WHITE,H::Left);
            // 健康提醒设置沿用主页的标题 + 喝水/久坐切换，切到哪边就设置哪边。
            if self.page==2 && self.health_time {c.text(31.0,25.0,"提醒时段",size::TITLE,W::Bold,theme::WHITE,H::Left);}
            else if self.page==2 {let sv=self.sit_view_t.pos.clamp(0.0,1.0);self.health_tabs(c,31.0,sv);}
            else {c.text(37.0,25.0,"专注设置",size::TITLE,W::Bold,theme::WHITE,H::Left);}
            // 「提醒时段」二级页的返回先回到健康提醒设置，再退出设置。
            if c.hit(9.0,7.0,28.0,23.0,"subpage-back").clicked(){
                if self.page==2 && self.health_time {self.health_time=false;} else {self.subpage=None;self.settings_editing=false;}
            }
            // 岛内设置页不翻页：残留的左右箭头会盖在设置内容上（用户反馈）。
            self.page_settings(c);return;
        }
        let e = self.page_e();
        let in_tx = e < PAGE_TURN_DURATION && self.page_from != self.page;
        if in_tx {
            // 上游 v0.6.70：旧页停在切页瞬间的位置淡出，新页朝目标单向滑入。
            // 标题独立控制透明度、先退后进，避免两页汉字在中间帧叠成重影。
            let old_a = Self::page_slide_alpha(self.page_from_elapsed) * (1.0 - smoothstep(0.0, 0.16, e));
            let new_a = Self::page_slide_alpha(e);
            if old_a > 0.0 {
                let oc = c.faded(old_a).ghost();
                let old_header = c.faded(Self::page_header_alpha(self.page_from_elapsed) * (1.0 - smoothstep(0.0, 0.10, e))).ghost();
                self.page_title(self.page_from, &old_header);
                // 旧页控件走矢量玻璃（ctl_on_gpu 对 old_page_render 返回 false），
                // 矢量片没有折射但白边恒定（glass_chrome），随 old_a 一起淡出；
                // GPU 透镜没有透明度通道，留着只会变成一颗不跟随淡出的空玻璃。
                self.old_page_render=true;
                self.render_page(self.page_from, &oc.shifted(self.page_from_offset, 0.0), &old_header, env, &mut Vec::new());
                self.old_page_render=false;
            }
            let header = c.faded(Self::page_header_alpha(e));
            let header = if e < 0.12 { header.ghost() } else { header };
            self.page_title(self.page, &header);
            let nc = c.faded(new_a);
            let nc = if e < 0.12 { nc.ghost() } else { nc };
            let nc = nc.shifted(self.page_slide_offset(e), 0.0);
            self.render_page(self.page, &nc, &header, env, cmds);
        } else {
            self.page_title(self.page, c);
            self.render_page(self.page, c, c, env, cmds);
        }
        self.nav(c);
        if self.page==0 && !self.video_page() && c.live {self.draw_music_volume(c,cmds);}
    }

    fn shows_hold_open(&self)->bool {
        self.hold_open || self.page==SHELF_PAGE && self.calendar.draft.is_none() && self.task_dialog.is_none()
    }
    fn draw_hold_open(&mut self,c:&Card) {
        let alpha=crate::anim::smoothstep(if self.player.now.is_music(){0.65}else{0.0},1.0,self.hold_slot);
        if alpha<=0.001 {return;}
        let Some(button)=c.edge_control(354.0,5.0,25.0,26.0) else{return;};
        let visible=self.shows_hold_open();
        let button=button.faded(alpha);
        let button=if visible && alpha>0.8 {button}else{button.ghost()};
        let response=button.hit(354.0,5.0,25.0,26.0,"hold-open")
            .on_hover_text(if self.hold_open {crate::t!("app.unpin_open")}else{crate::t!("app.keep_open")})
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        if response.clicked() {
            self.hold_open=!self.hold_open;
            self.hover_lock=false;
            self.leave_since=None;
            self.forced_open_until=0.0;
        }
        let (hover,press)=button.hover_t(&response);
        let active=c.ui.ctx().animate_bool_with_time(egui::Id::unique("hold-open-active"),self.hold_open,0.12);
        let bg=crate::paint::mix(Color32::from_white_alpha((hover*30.0) as u8),Color32::from_rgb(35,77,65),active);
        let fg=crate::paint::mix(crate::paint::mix(theme::GRAY,theme::WHITE,hover),Color32::from_rgb(181,244,220),active);
        button.circle(367.0,18.0,10.5,bg);
        crate::paint::hold_pin(&button.scaled(367.0,18.0,1.0-press*0.1),367.0,18.0,active,fg);
    }

    /// 翻页箭头的锚点：`nav()` 的点击区与 `ctl_geom()` 的 GPU 透镜必须逐像素一致，
    /// 否则切页/换停靠后图标与可点区域错开。统一从这里取，不各自算一份。
    pub(crate) fn nav_arrow_y(&self)->f32 {
        let anchor_y=if self.page==6||self.page==8 {88.0} else {68.0};
        match self.dock() {
            model::Dock::Top=>anchor_y,
            model::Dock::Bottom=>self.h.pos-PH+anchor_y,
            model::Dock::Left|model::Dock::Right=>anchor_y+(self.h.pos-PH)/2.0,        }
    }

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
        let shortcut_slot = 26.0;
        let group_gap = 14.0;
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
                // 新审批请求：在岛上弹一条提醒卡片（每个 id 只弹一次）。
                let pending=s.pending();
                if self.agent_alerted.len()>1000 {self.agent_alerted.clear();}
                for req in pending {
                    if self.agent_alerted.insert(req.id) {
                        let agent=match req.agent{crate::agent_approval::Agent::ClaudeCode=>"Claude Code",crate::agent_approval::Agent::Codex=>"Codex"};
                        self.alert("AI 工具请求审批",format!("{agent} 想执行 {}：{}（到 设置 → 自定义与集成 → AI 会话 处理）",req.tool_name,req.summary),usize::MAX,true);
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
        if self.pomo.running && !self.module_on(FOCUS_PAGE) {self.pomo.running=false;}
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

        if self.module_on(WATER_PAGE) && self.water.remind && !self.health_pending[HealthReminder::Water as usize] && self.water.percent() < 100.0 && self.remind_window(env) && self.t - self.last_reminder >= self.settings.water_minutes as f64 * 60.0 {
            self.alert("喝水时间到了", crate::t!("app.take_a_break_and_drink_ml_of_water", arg0 = self.settings.serving_ml), 2, true);
        }
        // 专注阶段不打断，等专注结束（通常正好进入休息）再提醒。
        let focusing = self.pomo.running && self.pomo.phase == Phase::Focus;
        if self.module_on(WATER_PAGE) && self.settings.sit_remind && !self.health_pending[HealthReminder::Sit as usize] && !focusing && self.remind_window(env) && self.t >= self.sit_due() {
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

    pub fn on_drop(&mut self, files: Vec<PathBuf>) {
        if !self.settings.visible_pages[3] || files.is_empty() { return; }
        self.drag_hot = false;
        self.drag_saved = None;
        if self.page != 3 {
            self.go(3, 1.0);
        }
        let (mut added,mut duplicate,mut failed) = (0,0,0);
        for p in files {
            if !p.exists() {failed+=1;continue;}
            if self.shelf.items.contains(&p) {
                duplicate+=1;
                continue;
            }
            if self.shelf.add(&p).is_ok() {
                self.shelf_born.insert(p.clone(), self.t);
                added += 1;
            }else{failed+=1;}
        }
        let message=if added==0 && failed==0 {
            if duplicate==1{crate::t!("app.this_file_is_already_on_the_shelf").into()}else{crate::t!("app.these_files_are_already_on_the_shelf").into()}
        }else if added==0 && duplicate==0 {crate::t!("app.file_missing_or_inaccessible").into()}
        else {
            let mut parts=Vec::new();
            if added>0{parts.push(crate::t!("app.files_added_added", added = added));}
            if duplicate>0{parts.push(crate::t!("app.already_on_shelf_duplicate", duplicate = duplicate));}
            if failed>0{parts.push(crate::t!("app.could_not_add_failed", failed = failed));}
            parts.join("，")
        };
        self.say(message);
        if added>0 {
            self.pet.react(PetState::Happy);
            self.shelf_first = self.shelf.items.len().saturating_sub(5);
        }
    }

    /// 待办输入框：真正的 egui 文本框，放在待办卡片顶部那一行。
    fn input_field(&mut self, ui: &mut egui::Ui, origin: Pos2, cmds: &mut Vec<Cmd>) {
        let rect = Rect::from_min_size(origin + Vec2::new(222.0, 37.0), Vec2::new(142.0, 18.0));
        let mut buf = std::mem::take(&mut self.buf);
        let te = egui::TextEdit::singleline(&mut buf)
            .id(egui::Id::unique("todo-input"))
            .frame(egui::Frame::NONE)
            .margin(egui::Margin::ZERO)
            .text_color(theme::WHITE)
            .font(theme::font(size::BODY, W::Regular))
            .hint_text(egui::RichText::new(crate::t!("app.add_a_task_and_press_enter")).color(theme::DIM).font(theme::font(size::BODY, W::Regular)))
            .desired_width(rect.width());
        let resp = ui.put(rect, te);
        let first_focus=!self.todo_input_focused;
        self.buf=buf;
        let lost_window=ui.input(|i|i.events.iter().any(|event|matches!(event,egui::Event::WindowFocused(false))));
        if !first_focus && !self.todo_ime_frame && self.adding && self.buf.trim().is_empty() && (resp.clicked_elsewhere() || lost_window) {
            resp.surrender_focus();
            self.cancel_edit();
            return;
        }
        if first_focus {
            self.todo_input_focused=true;
            resp.request_focus();
            cmds.push(Cmd::Focus);
        }
        let submit = ui.input(|i| i.key_pressed(egui::Key::Enter));
        if submit {
            let text = self.buf.trim().to_string();
            let mut added=false;
            if let Some(i) = self.editing {
                if !text.is_empty() && i < self.todos.items.len() {
                    self.todos.items[i].text = text;
                    self.todos.save();
                }
            } else if !text.is_empty() {
                self.todo_first = 0;
                self.todos.items.insert(0, model::TodoItem::new(text));
                self.todos.save();
                self.todo_pop.vel += 6.0;
                added=true;
            }
            self.cancel_edit();
            if added {self.open_task_reminder(0);}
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
