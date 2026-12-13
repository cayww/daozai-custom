//! 每帧输入/输出协议：外壳喂给岛体的 `Env`、岛体交给外壳的 `Cmd`。
//!
//! 从 `app.rs` 搬出；`app.rs` 用 `pub use` 保持旧路径。
use crate::calendar;
use crate::mail;
use crate::messenger::Unread;
use crate::smtc::{NowPlaying, Transport};
use eframe::egui::{Pos2, Rect};
use std::path::PathBuf;

/// 每帧由外壳提供的外部世界。
#[derive(Clone)]
pub struct Env {
    pub t: f64,
    /// 岛所在屏幕的短交互动效帧间隔（跟随显示器刷新率，默认 60fps）。
    pub interaction_interval: std::time::Duration,
    /// `HH:MM:SS`
    pub clock: String,
    /// `YYYY-MM-DD`
    pub today: String,
    /// 顶栏日期，例如 `10月28日 周三`
    pub date: String,
    pub battery: Option<u8>,
    pub charging: bool,
    /// 互联网连接状态；未知时不触发表情提醒。
    pub network: Option<bool>,
    /// 光标位置（与 `frame` 传入的 `win` 同一坐标系）；不在窗口附近时为 None。
    pub cursor: Option<Pos2>,
    /// Windows 虚拟桌面中的鼠标物理坐标，跨屏时独立于岛体窗口。
    pub desktop_cursor: Option<(i32, i32)>,
    pub cancel_position_drag: bool,
    /// 窗口移开后也能在原生桌面上识别松手。
    pub primary_down: Option<bool>,
    pub idle_seconds: Option<f64>,
    /// 当前会话是否处于锁屏（Win + L、自动锁屏、唤醒后的登录界面）。
    pub screen_locked: bool,
    /// 是否正在录屏（插件敏感值遮挡用；上游 v0.6.70）。
    pub recording: bool,
    /// 因「全屏时隐藏」而隐藏岛体，沿用外壳对设置和所在屏幕的判断。
    pub fullscreen_hidden: bool,
    /// 全局热键刚被按下（外壳消费一次后清零）。
    pub island_hotkey_pressed: bool,
    /// 前台浏览器的顶部是否与岛重叠；岛仔自身窗口或暂不可读时为 None。
    pub browser_at_top: Option<bool>,
    pub media: NowPlaying,
    /// 系统主音量（0..100, 是否静音）；v0.5.4 音量条与系统双向同步。
    pub volume: Option<(u32, bool)>,
    /// 已连接的蓝牙音频设备（名称 + 可选电量）。
    pub bt: Vec<crate::bt::Device>,
    /// 蓝牙接收器设备（上游无线设备页）。
    pub receivers: Vec<crate::bt::Device>,
    /// 蓝牙服务是否已经完成首次扫描。
    pub bt_ready: bool,
    /// 岛所在屏幕（与 `win` 同一坐标系，逻辑点）；用于让通知详情留在屏幕内。
    pub screen: Option<Rect>,
    /// 窗口左上角在屏幕上的逻辑坐标：GPU 折射抓屏要用它换到屏幕绝对位置。
    pub window_origin: [f32; 2],
    /// 毛玻璃皮肤：岛体四周采样得到的背景色（sRGB 0..1）。
    pub backdrop: Option<[f32; 3]>,
    /// 毛玻璃皮肤：系统背景模糊当前是否生效。
    pub glass_blur: bool,
    /// 不支持逐像素透明的兼容后端需要按内容轮廓裁剪窗口。
    pub opaque_surface: bool,
}

impl Default for Env {
    fn default() -> Self {
        Self {
            t: 0.0,
            interaction_interval: crate::display_layout::DEFAULT_INTERACTION_INTERVAL,
            clock: String::new(), today: String::new(), date: String::new(),
            battery: None, charging: false, network: None, cursor: None, desktop_cursor: None,
            cancel_position_drag: false, primary_down: None, idle_seconds: None, screen_locked: false,
            recording: false, fullscreen_hidden: false, island_hotkey_pressed: false, browser_at_top: None, media: NowPlaying::default(),
            volume: None, bt: Vec::new(), bt_ready: false, receivers: Vec::new(),
            screen: None, window_origin: [0.0; 2], backdrop: None, glass_blur: false, opaque_surface: false,
        }
    }
}

impl Env {
    pub fn hour(&self) -> usize {
        self.clock.get(0..2).and_then(|s| s.parse().ok()).unwrap_or(12)
    }
    pub fn minute(&self) -> u32 {
        self.clock.get(3..5).and_then(|s| s.parse().ok()).unwrap_or(0)
    }
}


#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotificationSound { Silent, System, Health }


/// 交给外壳执行的副作用。
#[derive(Clone, Debug, PartialEq)]
pub enum Cmd {
    /// 上游插件通知详情入口。
    #[cfg(windows)]
    OpenPluginNotice { source: String, id: String, session: String },
    Media(Transport),
    Open(PathBuf),
    ViewMessenger(Unread),
    OpenUrl(String),
    /// 需要键盘输入：外壳应让窗口可激活并取得焦点。
    Focus,
    Reveal(PathBuf),
    Copy(String),
    /// 验证码专用复制：写入剪贴板但不进入岛仔的剪贴板历史（避免明文长期留存）。
    CopyOtp(String),
    Notify(String, String, NotificationSound),
    RequestNotifications,
    RequestQqNotifications,
    DisconnectNotifications,
    /// 开机启动开关的目标状态（三态里只有 On/Off 两种可写）。
    SetAutostart(bool),
    #[cfg(windows)]
    TestTaskCalendar { config: crate::calendar::Config, password: String, id: u64 },
    #[cfg(windows)]
    SyncTaskCalendar(crate::calendar::Config),
    #[cfg(windows)]
    SetIslandHotkey { enabled: bool, key: String },
    AddFiles,
    DragFile(PathBuf),
    QuotaRefresh,
    QuotaConnected,
    QuotaChooseFile,
    /// 选择 MAA 可执行文件（设置页 MAA 分组）。
    PickMaaExe,
    /// 选择 MAA 日志目录（设置页 MAA 分组）。
    PickMaaLogDir,
    /// 把系统主音量设为 0..100（v0.5.4 音量条）。
    SetVolume(u32),
    /// 切换系统静音。
    ToggleMute,
    /// 音量命令携带点击时的播放器身份，避免切换歌曲来源后误调其他应用。
    MusicVolume(Transport,String),
    /// v0.5.5：账号清单变了，让外壳重新同步收信线程。
    MailSync,
    /// 测试某个邮箱的连接（授权码只在内存里传给工作线程）。
    MailTest(mail::Account, String),
    MailManage(crate::mail_manage::Request),
    /// v0.5.6：用临时密码试连日历，成功后才允许落盘。
    CalendarTest(calendar::Config, String),
    /// 让外壳立即同步一次日历。
    CalendarSync,
    CalendarMonth(chrono::NaiveDate),
    /// 断开并删除日历配置（凭据由界面删除）。
    CalendarForget,
    /// 选择 .ics 文件导入本机日程。
    CalendarImport,
    /// 重启岛仔（切换渲染方式后生效）。
    RestartApp,
    /// 应用内更新已就绪：摘托盘后退出，让安装脚本替换 exe（它会拉起新进程）。
    ExitForUpdate,
}

