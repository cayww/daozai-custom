//! 持久化与状态模型。
//!
//! 文件布局与原工具同名同结构（原工具字符串中可见的路径与键名），但默认目录
//! 用独立的 `%APPDATA%\DaozaiCustom`，避免与原工具的 `%APPDATA%\Nusa` 互相覆盖：
//!   %APPDATA%\DaozaiCustom\settings.txt   -> pet=0/1, minimal=0/1
//!   %APPDATA%\DaozaiCustom\todo.txt
//!   %APPDATA%\DaozaiCustom\water.txt      -> bottle=<ml> / goal=<ml> / start=YYYY-MM-DD
//!   %APPDATA%\DaozaiCustom\shelf.txt      -> 置物清单（每行一个绝对路径）
//!
//! 设置环境变量 `DAOZAI_DATA_DIR` 可把以上目录整体改到别处（用于与已安装的
//! 原工具并存、或跑测试时不碰真实数据）。

use std::fs;
use std::path::{Path, PathBuf};
use crate::locale::Language;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WechatWakeMethod {
    #[default]
    Tray,
    Shortcut,
}

impl WechatWakeMethod {
    fn key(self) -> &'static str {
        match self {
            Self::Tray => "tray",
            Self::Shortcut => "shortcut",
        }
    }

    fn parse(value: &str) -> Self {
        if value == "shortcut" { Self::Shortcut } else { Self::Tray }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct WechatWakeShortcut {
    pub(crate) modifiers: u8,
    pub(crate) key: u16,
}

impl WechatWakeShortcut {
    pub(crate) const ALT: u8 = 1;
    pub(crate) const CTRL: u8 = 2;
    pub(crate) const SHIFT: u8 = 4;

    pub(crate) fn parse(value: &str) -> Option<Self> {
        let mut parts = value.split(['+', '＋']).map(str::trim);
        let key = parts.next_back()?.to_ascii_uppercase();
        let key = match key.as_bytes() {
            [key @ (b'A'..=b'Z' | b'0'..=b'9')] => u16::from(*key),
            // 上游 v0.6.73：微信唤起组合键支持空格。
            _ if matches!(key.as_str(), "SPACE" | "空格") => 0x20,
            _ => 0x6f + key.strip_prefix('F')?.parse::<u16>().ok().filter(|key| (1..=12).contains(key))?,
        };
        let mut modifiers = 0;
        for part in parts {
            let modifier = match part.to_ascii_lowercase().as_str() {
                "alt" => Self::ALT,
                "ctrl" | "control" => Self::CTRL,
                "shift" => Self::SHIFT,
                _ => return None,
            };
            if modifiers & modifier != 0 {
                return None;
            }
            modifiers |= modifier;
        }
        // Alt+F4 由 Windows 用来关闭当前窗口。
        (modifiers != 0 && !(modifiers & Self::ALT != 0 && key == 0x73))
            .then_some(Self { modifiers, key })
    }
}

fn env_dir(key: &str) -> PathBuf {
    PathBuf::from(std::env::var(key).unwrap_or_else(|_| ".".into()))
}

pub fn config_dir() -> PathBuf {
    if let Ok(root) = std::env::var("DAOZAI_DATA_DIR") {
        return PathBuf::from(root);
    }
    env_dir("APPDATA").join("DaozaiCustom")
}

fn read_kv(path: &Path) -> Vec<(String, String)> {
    let mut out = Vec::new();
    if let Ok(text) = fs::read_to_string(path) {
        for line in text.trim_start_matches('\u{feff}').lines() {
            if let Some((k, v)) = line.split_once('=') {
                out.push((k.trim().to_string(), v.trim().to_string()));
            }
        }
    }
    out
}

fn write_kv(path: &Path, pairs: &[(String, String)]) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let body: String = pairs
        .iter()
        .map(|(k, v)| format!("{k}={v}\n"))
        .collect();
    atomic_write(path, body.as_bytes())
}

pub(crate) fn load_health_pending()->[bool;2] {
    let mut pending=[false;2];
    for (key,value) in read_kv(&config_dir().join("health-pending.txt")) {
        match key.as_str() {"water"=>pending[0]=value=="1","sit"=>pending[1]=value=="1",_=>{}}
    }
    pending
}

pub(crate) fn save_health_pending(pending:[bool;2]) {
    let _=write_kv(&config_dir().join("health-pending.txt"),&[
        ("water".into(),u8::from(pending[0]).to_string()),
        ("sit".into(),u8::from(pending[1]).to_string()),
    ]);
}

pub(crate) fn atomic_write(path:&Path,body:&[u8])->std::io::Result<()> {
    use std::io::Write;
    use std::sync::atomic::{AtomicU64,Ordering};
    static SERIAL:AtomicU64=AtomicU64::new(0);
    let (tmp,mut file)=loop {
        let mut name=path.file_name().ok_or_else(||std::io::Error::other("缺少文件名"))?.to_os_string();
        name.push(format!(".{}-{}.tmp",std::process::id(),SERIAL.fetch_add(1,Ordering::Relaxed)));
        let tmp=path.with_file_name(name);
        match fs::OpenOptions::new().write(true).create_new(true).open(&tmp) {
            Ok(file)=>break (tmp,file),
            Err(e) if e.kind()==std::io::ErrorKind::AlreadyExists=>continue,
            Err(e)=>return Err(e),
        }
    };
    let result=file.write_all(body).and_then(|_|file.sync_all());
    drop(file);
    let result=result.and_then(|_|replace_file_pub(&tmp,path));
    if result.is_err(){let _=fs::remove_file(&tmp);}
    result
}

pub(crate) fn replace_file_pub(tmp:&Path,path:&Path)->std::io::Result<()> {
    let result=fs::rename(tmp,path);
    #[cfg(windows)]
    if result.as_ref().is_err_and(|e|e.kind()==std::io::ErrorKind::CrossesDevices) {
        use std::os::windows::ffi::OsStrExt;
        use windows::core::PCWSTR;
        use windows::Win32::Storage::FileSystem::{MoveFileExW,MOVEFILE_COPY_ALLOWED,MOVEFILE_REPLACE_EXISTING,MOVEFILE_WRITE_THROUGH};
        // Windows 目录映射可能将同目录替换报告为跨卷，交给系统复制并替换。
        let source:Vec<u16>=tmp.as_os_str().encode_wide().chain(Some(0)).collect();
        let target:Vec<u16>=path.as_os_str().encode_wide().chain(Some(0)).collect();
        return unsafe{MoveFileExW(PCWSTR(source.as_ptr()),PCWSTR(target.as_ptr()),MOVEFILE_REPLACE_EXISTING|MOVEFILE_COPY_ALLOWED|MOVEFILE_WRITE_THROUGH)}.map_err(std::io::Error::other);
    }
    result
}

pub(crate) fn replace_file(tmp:&Path,path:&Path)->std::io::Result<()> {
    let result=fs::rename(tmp,path);
    #[cfg(windows)]
    if result.as_ref().is_err_and(|e|e.kind()==std::io::ErrorKind::CrossesDevices) {
        use std::os::windows::ffi::OsStrExt;
        use windows::core::PCWSTR;
        use windows::Win32::Storage::FileSystem::{MoveFileExW,MOVEFILE_COPY_ALLOWED,MOVEFILE_REPLACE_EXISTING,MOVEFILE_WRITE_THROUGH};
        let source:Vec<u16>=tmp.as_os_str().encode_wide().chain(Some(0)).collect();
        let target:Vec<u16>=path.as_os_str().encode_wide().chain(Some(0)).collect();
        return unsafe{MoveFileExW(PCWSTR(source.as_ptr()),PCWSTR(target.as_ptr()),MOVEFILE_REPLACE_EXISTING|MOVEFILE_COPY_ALLOWED|MOVEFILE_WRITE_THROUGH)}.map_err(std::io::Error::other);
    }
    result
}

/// 岛体配色皮肤（与形状独立，可任意组合）。
/// - 经典：纯黑；奶油：暖白底深棕字、橙色强调（参考 Oyen）；
/// - 毛玻璃·浅 / 毛玻璃·深：系统实时模糊 + 浅色或深色玻璃。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Skin {
    #[default]
    Classic,
    Cream,
    GlassLight,
    GlassDark,
    Fluid,
    Liquid,
}

impl Skin {
    pub const ALL: [Skin; 6] = [Skin::Classic, Skin::Cream, Skin::GlassLight, Skin::GlassDark, Skin::Fluid, Skin::Liquid];
    pub fn key(self) -> &'static str {
        match self { Self::Classic => "classic", Self::Fluid => "fluid", Self::Cream => "cream", Self::GlassLight => "glass_light", Self::GlassDark => "glass", Self::Liquid => "liquid_glass" }
    }
    pub fn parse(value: &str) -> Self {
        match value { "fluid" => Self::Fluid, "cream" => Self::Cream, "glass_light" => Self::GlassLight, "glass" | "glass_dark" => Self::GlassDark, "liquid_glass" | "liquid" => Self::Liquid, _ => Self::Classic }
    }
    pub fn label(self) -> &'static str {
        match self { Self::Classic => crate::tr!("经典", "Classic"), Self::Fluid => crate::tr!("悬浮云", "Floating Cloud"), Self::Cream => crate::tr!("奶油", "Cream"), Self::GlassLight => crate::tr!("毛玻璃·浅", "Frosted Light"), Self::GlassDark => crate::tr!("毛玻璃·深", "Frosted Dark"), Self::Liquid => crate::tr!("液态玻璃", "Liquid Glass") }
    }
    pub fn description(self) -> &'static str {
        match self {
            Self::Classic => crate::tr!("纯黑岛体，与屏幕刘海融为一体，资源占用最低。", "A black island that blends into the screen edge and uses the fewest resources."),
            Self::Fluid => crate::tr!("半透明灰底随音乐封面换色，光晕跟随鼠标，播放进度带有渐隐光尾。皮肤作者：啵（@hanhb123）。", "A translucent skin tinted by album art, with a cursor glow and a fading progress trail. By @hanhb123."),
            Self::Cream => crate::tr!("暖白底色配深棕文字和橙色强调，柔和明亮。", "Warm white with dark brown text and orange accents."),
            Self::GlassLight => crate::tr!("浅色磨砂玻璃，透出身后桌面的颜色，文字为深色；按背景明暗自动调整，保证清晰。", "Light frosted glass with dark text that adapts to the background."),
            Self::GlassDark => crate::tr!("深色磨砂玻璃，透出身后桌面的颜色，文字为白色；按背景明暗自动调整，保证清晰。", "Dark frosted glass with light text that adapts to the background."),
            Self::Liquid => crate::tr!("液态玻璃，GPU 物理折射 + 真实桌面底片，自动切深/浅材质，无需开启兼容渲染。皮肤作者：轻九九九（@cayww）", "Liquid glass with GPU refraction and a live desktop backdrop, auto light/dark material, no compatibility rendering needed. By @cayww"),
        }
    }
    pub fn is_glass(self) -> bool { matches!(self, Self::GlassLight | Self::GlassDark) }
}

/// 岛体形状：贴着屏幕顶边的刘海，或悬浮在顶边下方的胶囊。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum IslandShape {
    #[default]
    Notch,
    Pill,
}

impl IslandShape {
    pub const ALL: [IslandShape; 2] = [IslandShape::Notch, IslandShape::Pill];
    pub fn key(self) -> &'static str {
        match self { Self::Notch => "notch", Self::Pill => "pill" }
    }
    pub fn parse(value: &str) -> Self {
        match value { "pill" => Self::Pill, _ => Self::Notch }
    }
    pub fn label(self) -> &'static str {
        match self { Self::Notch => crate::tr!("刘海", "Notch"), Self::Pill => crate::tr!("胶囊", "Pill") }
    }
    pub fn description(self) -> &'static str {
        match self {
            Self::Notch => crate::tr!("贴着屏幕顶边，顶部两侧向外柔和过渡，像屏幕刘海。", "A notch with curved shoulders that sit flush with the screen edge."),
            Self::Pill => crate::tr!("悬浮在屏幕顶边下方，四角圆润，收起时是完整的胶囊。", "A rounded pill that floats just inside the screen edge."),
        }
    }
}

/// 岛体停靠的屏幕边缘：顶部为横向刘海 / 胶囊，左右两侧为竖向排列。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Dock {
    #[default]
    Top,
    /// 底部停靠（上游 v0.6.70：向上展开并跟随自动隐藏的任务栏）。
    Bottom,
    Left,
    Right,
}

impl Dock {
    pub const ALL: [Dock; 4] = [Dock::Top, Dock::Bottom, Dock::Left, Dock::Right];
    pub fn key(self) -> &'static str {
        match self { Self::Top => "top", Self::Bottom => "bottom", Self::Left => "left", Self::Right => "right" }
    }
    pub fn parse(value: &str) -> Self {
        match value { "bottom" => Self::Bottom, "left" => Self::Left, "right" => Self::Right, _ => Self::Top }
    }
    pub fn label(self) -> &'static str {
        match self { Self::Top => crate::tr!("顶部", "Top"), Self::Bottom => crate::tr!("底部", "Bottom"), Self::Left => crate::tr!("左侧", "Left"), Self::Right => crate::tr!("右侧", "Right") }
    }
    pub fn is_side(self) -> bool { matches!(self, Self::Left | Self::Right) }
}

/// 岛体大小（百分比）的范围与步进。
pub const ISLAND_SIZE_MIN: u32 = 80;
pub const ISLAND_SIZE_MAX: u32 = 140;
pub const ISLAND_SIZE_STEP: u32 = 5;
/// 水平位置：-100 = 最左，0 = 居中，100 = 最右（按可移动范围的百分比）。
pub const ISLAND_OFFSET_MAX: i32 = 100;

pub fn island_size_value(value: u32) -> u32 {
    let value = value.clamp(ISLAND_SIZE_MIN, ISLAND_SIZE_MAX);
    (value + ISLAND_SIZE_STEP / 2) / ISLAND_SIZE_STEP * ISLAND_SIZE_STEP
}

/// 收起时与时钟并排显示的日期（上游 v0.6.70 常驻日期）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ResidentDate {
    #[default]
    Off,
    Gregorian,
    LunarOnly,
    Lunar,
}
impl ResidentDate {
    pub fn key(self) -> &'static str {
        match self { Self::Off => "off", Self::Gregorian => "gregorian", Self::LunarOnly => "lunar-only", Self::Lunar => "lunar" }
    }
    pub fn parse(value: &str) -> Self {
        match value { "gregorian" => Self::Gregorian, "lunar-only" => Self::LunarOnly, "lunar" => Self::Lunar, _ => Self::Off }
    }
}

/// 液态玻璃深/浅主题由谁决定。
/// - 自动（默认）：按抓屏背景亮度切换，沿用相对亮度 0.23/0.39 滞回 + 指数平滑；
/// - 深 / 浅：用户固定指定，忽略背景采样。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LiquidTheme {
    #[default]
    Auto,
    Dark,
    Light,
}
impl LiquidTheme {
    pub const ALL: [LiquidTheme; 3] = [LiquidTheme::Auto, LiquidTheme::Dark, LiquidTheme::Light];
    pub fn key(self) -> &'static str {
        match self { Self::Auto => "auto", Self::Dark => "dark", Self::Light => "light" }
    }
    pub fn parse(value: &str) -> Self {
        match value { "dark" => Self::Dark, "light" => Self::Light, _ => Self::Auto }
    }
    /// 自动模式下由亮度算出的目标（1 = 浅底深字，0 = 深底白字）；手动模式直接固定。
    pub fn target(self, luma: f32, current: f32) -> f32 {
        match self {
            Self::Dark => 0.0,
            Self::Light => 1.0,
            // 阈值按 WCAG 相对亮度：0.23/0.39 ≈ 原 sRGB 均值的 0.52/0.66。
            Self::Auto => if luma > 0.39 { 1.0 } else if luma < 0.23 { 0.0 } else { current },
        }
    }

    /// 自动模式用 OKLab 感知亮度 L* 判断深/浅：0.61/0.73 对应 WCAG 0.23/0.39
    /// 的 sRGB 灰阶分界，但更贴近「看起来是深还是浅」。WCAG luma 另用于文字对比度。
    pub fn target_tone(self, tone: f32, current: f32) -> f32 {
        match self {
            Self::Dark => 0.0,
            Self::Light => 1.0,
            Self::Auto => if tone > 0.73 { 1.0 } else if tone < 0.61 { 0.0 } else { current },
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum OrderedPage<'a> {
    Builtin(usize),
    Plugin(&'a str),
}

pub(crate) fn ordered_pages<'a>(
    builtin: &'a [usize],
    plugins: &'a [(String, usize)],
    discovered: impl Iterator<Item = &'a str> + 'a,
) -> impl Iterator<Item = OrderedPage<'a>> + 'a {
    (0..=builtin.len()).flat_map(move |slot| {
        plugins.iter().filter_map(move |(id, position)| (*position == slot).then_some(OrderedPage::Plugin(id)))
            .chain(builtin.get(slot).copied().map(OrderedPage::Builtin))
    }).chain(
        discovered.filter(move |id| !plugins.iter().any(|(saved, _)| saved == id))
            .map(OrderedPage::Plugin),
    )
}

/// 开机启动的真实状态。`DisabledByWindows` 是「注册表项还在、但被系统『启动应用』关掉」，
/// 这种情况不能简单当成「关闭」，否则用户点了开关也看不出区别。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AutostartState {
    #[default]
    Off,
    On,
    DisabledByWindows,
}

impl From<bool> for AutostartState {
    fn from(enabled: bool) -> Self {
        if enabled { Self::On } else { Self::Off }
    }
}

#[derive(Clone, Debug)]
pub struct Settings {
    pub display_id: String,
    pub language: Language,
    /// 岛体皮肤、毛玻璃是否使用系统模糊、大小百分比、水平位置。
    pub skin: Skin,
    pub island_shape: IslandShape,
    pub glass_blur: bool,
    /// 液态玻璃深/浅主题：自动按背景采样，或用户手动固定深/浅。
    pub liquid_theme: LiquidTheme,
    /// 液态玻璃：展开/折叠瞬间边缘折射的增强倍数（0 = 关闭，默认 1.0）。
    /// 只影响形变那一百多毫秒，静止状态完全不受影响。
    pub liquid_morph: f32,
    /// 液态玻璃优先使用独立显卡。核显没有独立显存，玻璃的纹理与帧缓冲会全部从
    /// 系统内存分配（实测同一构建包：核显 548MB / 独显 274MB）。启动时决定，改后需重启。
    pub liquid_prefer_dgpu: bool,
    /// 液态玻璃：折射强度（CSS px，默认 48）。
    /// 边缘处背景被往内弯折的像素数，越大越像厚透镜。
    pub liquid_refract_px: f32,
    /// 液态玻璃：色散强度（CSS px，默认 8）。R / B 通道各自的采样位移，
    /// 红蓝实际分离是它的两倍。默认 8，比 12 低一档，因为
    /// 抓屏是 1:1 的锐利画面，12 在文字与封面边缘会先出彩边。
    pub liquid_chroma_px: f32,
    /// 液态玻璃：内部模糊（CSS px，默认 1.5）。
    /// 边缘折射带里的五点十字采样的步长，调大整个折射带更「磨」。
    pub liquid_blur_px: f32,
    /// 液态玻璃：折射带宽（CSS px，默认 87 ≈ 旧写死的 130 设备 px）。
    /// 折射从边缘往里延伸多深，小 = 只有边缘一圈在弯。
    pub liquid_band_px: f32,
    /// 液态玻璃：白边宽度（CSS px，默认 1.5）。
    pub liquid_edge_w_px: f32,
    /// WGC 抓屏是否包含鼠标指针。默认关，避免光标污染液态玻璃主题采样。
    pub liquid_cursor_capture: bool,
    /// 液态玻璃：白边亮度（0~1，默认 0.90）。
    pub liquid_edge_op: f32,
    /// 液态玻璃高光模式：0 = 左上角定向高光，1 = 整个边框均匀高光（默认 0）。
    /// 鼠标跟随已取消；shader 不再根据指针方向摆动光源。
    pub liquid_light_mode: f32,
    /// 控件弹簧刚度倍率：>1 更快更弹，<1 更慢更柔。乘在按压/入场弹簧刚度、
    /// 按压果冻幅度、进度条圆钮放大弹簧上（默认 2.0）。
    pub liquid_spring: f32,
    /// 控件弹簧阻尼比 ζ：小 = 弹跳多次更 Q 弹，1.0 = 不弹跳直接到位
    /// （默认 0.5 = 标准；作用于按压/入场/邮件指示器，圆钮放大弹簧恒为 1.0）。
    pub liquid_zeta: f32,
    /// 液态玻璃静止刷新率（Hz，默认 15）：无悬停/无动画时的重绘节拍。
    /// 30 = 静止不降档；收起深度休眠（1Hz）由 `liquid_deep_sleep` 单独开关。
    pub liquid_idle_fps: u8,
    /// 收起深度休眠开关（默认开）：收起 + 完全静止 2 分钟 → 整条管线降到 1Hz。
    /// 实测它只省电不省内存（内存大头在 Direct3D 12 抓屏管线），留开关给用户。
    pub liquid_deep_sleep: bool,
    /// 岛体投影开关（默认开）：胶囊外围的多层落影（`shape::shadow_mapped` 固定 4 层、
    /// 收起态 `pill_shadow` 同款 4 层）。关掉后 `shadow_k` 归零，玻璃外围不再画影子，
    /// 玻璃内部的接触阴影（shader 侧）不受影响。
    pub liquid_shadow: bool,
    pub island_size: u32,
    pub island_offset: i32,
    /// OLED 像素偏移：岛体收起静止时沿停靠边缓慢移动几个像素，减轻 OLED 静态显示留下的痕迹。
    /// 默认关闭，开启后也不改动 `island_offset`。
    pub oled_shift: bool,
    /// 停靠边缘；左右停靠时 `island_offset` 表示上下位置。
    pub dock: Dock,
    pub settings_theme: crate::settings_theme::SettingsTheme,
    pub pet: bool,
    pub minimal: bool,
    pub browser_minimal: bool,
    pub avoid_browsers: bool,
    pub avoid_apps: Vec<(String,String)>,
    pub visible_pages: [bool; 11],
    pub hidden_settings_pages: [bool; 11],
    pub page_order: [usize; 11],
    /// 快捷切换图标（页面管理插件提供）。
    // 以插件 ID 保存位置。数字表示该插件前面的内置页面数量。
    pub(crate) plugin_page_order: Vec<(String, usize)>,
    pub show_page_shortcuts: bool,
    pub hide_page_arrows: bool,
    pub show_clock: bool,
    pub show_battery: bool,
    pub show_weather: bool,
    /// 常驻栏性能槽的样式与指标（上游 v0.6.70）。
    pub performance_bar: crate::performance::BarStyle,
    pub performance_metrics: u16,
    pub show_performance: bool,
    pub performance_temperature: bool,
    pub(crate) performance_metric_order: Vec<crate::performance::Metric>,
    pub performance_view: crate::performance::View,
    /// 收起时常驻日期模式（上游 v0.6.70）。
    pub resident_date: ResidentDate,
    pub clock_12h: bool,
    pub clock_period: u8,
    pub clock_seconds: bool,
    pub(crate) resident_order: Vec<crate::bar_layout::ResidentItem>,
    pub system_hud: bool,
    pub input_language_hud: bool,
    pub bluetooth_notifications: bool,
    /// 无线设备页开关与常驻偏好（上游 v0.6.70）。
    pub show_bluetooth: bool,
    pub bluetooth_pinned: Vec<String>,
    pub bluetooth_resident_style: u8,
    pub bluetooth_resident_custom: bool,
    pub bluetooth_battery_notifications: bool,
    pub read_notifications:bool,
    pub wechat_notifications:bool,
    pub wecom_notifications:bool,
    pub feishu_notifications:bool,
    pub dingtalk_notifications:bool,
    /// 微信缩在托盘时，点提醒可唤起微信（默认关闭）。
    pub wechat_tray_open:bool,
    pub wechat_wake_method: WechatWakeMethod,
    pub wechat_wake_shortcut: String,
    pub qq_only:bool,
    pub notification_preview:bool,
    pub notifications: bool,
    /// 岛上提醒的同时发一条 Windows 系统通知（默认开启）；关闭后只在岛上提醒。
    pub system_notify: bool,
    /// 系统通知的提示音；岛上提醒本身不发声。
    pub sound: bool,
    pub lyrics_enabled:bool,
    pub island_lyrics:bool,
    /// 收起态岛内歌词是否用插件提供的组合样式（上游 v0.6.73）。
    pub island_lyric_style:bool,
    /// 展开页歌词是否用插件提供的组合样式（上游 v0.6.73）。
    pub expanded_lyric_style:bool,
    pub lyric_delay_ms:i32,
    pub hide_fullscreen: bool,
    pub exclude_from_capture: bool,
    /// 启用顶栏适配，按显示方式避让顶栏或保持岛体在顶栏上方。
    pub avoid_top_bar: bool,
    pub top_bar_on_top: bool,
    pub focus_minutes: u32,
    pub rest_minutes: u32,
    pub water_minutes: u32,
    pub serving_ml: u32,
    pub water_start: u32,
    pub water_end: u32,
    /// 久坐提醒：连续使用电脑达到 sit_minutes 分钟后提醒起身；与喝水共用提醒时段。
    pub sit_remind: bool,
    pub sit_minutes: u32,
    /// 午休免打扰：lunch_start..lunch_end（一天中的分钟数）内喝水和久坐都不提醒。
    pub lunch_rest: bool,
    pub lunch_start: u32,
    pub lunch_end: u32,
    /// v0.5.5 邮件提醒：总开关、验证码高亮、轮询间隔（秒）、会议提前量（分钟）。
    pub mail_enabled: bool,
    pub mail_sync_operations:bool,
    pub mail_code_only_notifications: bool,
    pub mail_code: bool,
    pub mail_code_popup: bool,
    pub mail_code_hide_seconds:u32,
    pub mail_interval: u32,
    pub mail_ics: u32,
    pub ignored_mail_events: Vec<String>,
    /// v0.5.6 日程：还没配置时在岛上给一次「接入飞书日历」的提示；
    /// 用户点开设置或关掉后置 false，不再弹。
    pub calendar_prompt: bool,
    pub calendar_auto_sync: bool,
    /// 记录最近复制的文字（最近记录与固定条目均在本机保存）。
    pub clipboard_history: bool,
    /// 收起 ↔ 展开的过渡动效。
    pub open_anim: OpenAnim,
    /// 光标停在岛上多久才展开（毫秒，0 = 立即）。0–500，默认 200。
    /// 同时也是防误触阈值：太短会被鼠标路过触发，太长会觉得迟钝。
    pub hover_delay_ms: u32,
    /// 从「手机连接」读取手机电量，作为唯一的常驻电量来源（不回退本机电量）。
    pub phone_battery: bool,
    /// 网易云调试端口（CDP）控制：默认关，优先用 SMTC。开启后自动修快捷方式，
    /// 作为跳转兜底与应用内音量控制；关闭后跳转走 SMTC、音量走系统音量。
    pub netease_cdp_control: bool,
    /// AI Agent hooks（Claude Code / Codex）：装 hook 到各自配置，上报会话状态 + 审批。
    pub agent_hooks_enabled: bool,
    /// 通知保留更久，可在铃铛上重复悬停查看（关闭则 4.5 秒后消失）。
    /// 通知停留秒数（2–120）。停得久可以慢慢看，停得短不挡视线。
    pub notice_seconds: u32,
    /// 验证码卡片停留秒数（10–300，且不短于通知停留）。要给回看和点「复制」留时间。
    pub otp_seconds: u32,
    /// 旧开关，只用于兼容老的 settings.txt（读到它时折算成 notice_seconds）。
    pub notice_keep: bool,
    /// 收到含验证码的邮件时自动写入剪贴板。
    pub auto_copy_otp: bool,
    /// 兼容旧配置：更新检测现在强制开启，这个字段只保留读写不再控制行为。
    pub update_check: bool,
    /// 自动更新：开启后检测到新版自动下载并立即安装重启；关闭时仅弹窗提醒。
    pub auto_update: bool,
    /// 低电提醒阈值（百分比，0 = 关闭）。手机与本机共用，跨越阈值只提醒一次。
    pub battery_alert: u32,
    /// AI 额度提醒阈值（剩余百分比，0 = 关闭）。跌破提醒一次，回升后重新武装。
    pub quota_alert: u32,
    /// 通知关键词高亮：逗号分隔，命中时卡片左侧亮一条琥珀色竖条；空 = 关闭。
    pub notice_keywords: String,
    /// 勿扰时长（分钟，0 = 关闭）。只在本次运行内生效，重启后恢复为关闭。
    pub quiet_minutes: u32,
    /// 会议自动勿扰：日程开始时自动把勿扰开到会议结束。
    pub quiet_meeting: bool,
    /// 邮件面板上次选择的收件账号（空 = 全部账号），重启后沿用。
    pub mail_filter: String,
    /// 天气页要看的城市；留空表示按网络出口自动定位。
    pub weather_city: String,
    /// 用户确认的具体地点；刷新时直接使用坐标，避免同名城市重新匹配。
    pub weather_position: Option<crate::weather::Position>,
    /// 已保存、可在岛上下拉切换的城市（不含自动定位），最多 `weather::MAX_CITIES` 个。
    pub weather_saved: Vec<crate::weather::Position>,
    /// 兼容渲染：用 Direct3D 12 代替 OpenGL（部分显卡的 OpenGL 驱动会崩溃或画面错乱）。重启后生效。
    pub render_compat: bool,
    /// 自动切换到兼容渲染的原因；手动开启时为空。
    pub render_compat_reason: String,
}

/// 收起 ↔ 展开的过渡动效。刚度 k 越大越快，阻尼比 zeta < 1 会过冲、=1 为临界阻尼。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OpenAnim {
    /// 官方默认：欠阻尼垂落，末段约 5% 过冲。
    #[default]
    Elastic,
    /// 临界阻尼，无回弹。
    Smooth,
    /// 更快的刚度 + 更低的阻尼，回弹更明显。
    Snappy,
    /// 低刚度、大阻尼，慢慢铺开。
    Gentle,
    /// 不做形变动画，直接切换大小。
    Instant,
}

/// 一组动效的弹簧参数：(宽度刚度, 高度刚度, 收起刚度)，每项都是 `(k, zeta)`。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AnimTuning {
    pub open_w: (f32, f32),
    pub open_h: (f32, f32),
    pub close: (f32, f32),
}

impl OpenAnim {
    pub const ALL: [OpenAnim; 5] = [Self::Elastic, Self::Smooth, Self::Snappy, Self::Gentle, Self::Instant];
    pub fn key(self) -> &'static str {
        match self { Self::Elastic => "elastic", Self::Smooth => "smooth", Self::Snappy => "snappy", Self::Gentle => "gentle", Self::Instant => "instant" }
    }
    pub fn parse(value: &str) -> Self {
        match value { "smooth" => Self::Smooth, "snappy" => Self::Snappy, "gentle" => Self::Gentle, "instant" => Self::Instant, _ => Self::Elastic }
    }
    pub fn label(self) -> &'static str {
        match self { Self::Elastic => "弹性", Self::Smooth => "平滑", Self::Snappy => "轻快", Self::Gentle => "柔和", Self::Instant => "瞬时" }
    }
    pub fn description(self) -> &'static str {
        match self {
            Self::Elastic => "默认。欠阻尼弹簧，末段约 5% 过冲后回落，高度略软于宽度，像垂落下来。",
            Self::Smooth => "临界阻尼，没有回弹，展开和收起都干净利落。",
            Self::Snappy => "刚度更高、阻尼更低，展开更快，回弹也更明显。",
            Self::Gentle => "刚度低、阻尼大，慢慢铺开，适合不喜欢快速形变的时候。",
            Self::Instant => "不做形变动画，直接切换大小；仍保留悬停防误触的短暂延迟。",
        }
    }
    /// `None` 表示不做形变动画（瞬时切换）。
    pub fn tuning(self) -> Option<AnimTuning> {
        Some(match self {
            Self::Elastic => AnimTuning { open_w: (330.0, 0.70), open_h: (290.0, 0.74), close: (620.0, 1.0) },
            Self::Smooth  => AnimTuning { open_w: (300.0, 1.00), open_h: (260.0, 1.00), close: (620.0, 1.0) },
            Self::Snappy  => AnimTuning { open_w: (560.0, 0.58), open_h: (500.0, 0.62), close: (760.0, 1.0) },
            Self::Gentle  => AnimTuning { open_w: (170.0, 0.92), open_h: (150.0, 0.95), close: (320.0, 1.0) },
            Self::Instant => return None,
        })
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self { display_id: String::new(), language: Language::default(), skin: Skin::Classic, island_shape: IslandShape::Notch, glass_blur: true, liquid_theme: LiquidTheme::Auto, liquid_morph: 1.0, liquid_prefer_dgpu: true, liquid_refract_px: 48.0, liquid_chroma_px: 8.0, liquid_blur_px: 1.5, liquid_band_px: 87.0, liquid_edge_w_px: 1.5, liquid_cursor_capture: false, liquid_edge_op: 0.90, liquid_light_mode: 0.0, liquid_spring: 2.0, liquid_zeta: 0.5, liquid_idle_fps: 15, liquid_deep_sleep: true, liquid_shadow: true, island_size: 100, island_offset: 0, oled_shift: false, dock: Dock::Top, settings_theme: Default::default(), pet: true, minimal: false, browser_minimal: false, avoid_browsers: true, avoid_apps: Vec::new(), visible_pages: [true,true,true,true,true,true,true,true,true,false,false], hidden_settings_pages: [false; 11], page_order: [0,1,2,3,4,5,6,7,8,9,10], plugin_page_order: Vec::new(), show_page_shortcuts: true, hide_page_arrows: false, show_clock: true, show_battery: true, show_weather: true, performance_bar: Default::default(), performance_metrics: 7, show_performance: true, performance_temperature: false, performance_metric_order: Vec::new(), performance_view: Default::default(), resident_date: ResidentDate::Off, clock_12h: false, clock_period: 0, clock_seconds: false, resident_order: Vec::new(), system_hud: true, input_language_hud: true, bluetooth_notifications: true, show_bluetooth: true, bluetooth_pinned: Vec::new(), bluetooth_resident_style: 0, bluetooth_resident_custom: false, bluetooth_battery_notifications: true, system_notify: true, read_notifications:false, wechat_notifications:false, wecom_notifications:false, feishu_notifications:false, dingtalk_notifications:false, wechat_tray_open:false, wechat_wake_method:Default::default(), wechat_wake_shortcut:String::new(), qq_only:false, notification_preview:false, notifications: true, sound: false, lyrics_enabled:true, island_lyrics:false, island_lyric_style:true, expanded_lyric_style:true, lyric_delay_ms:-350, hide_fullscreen: true, exclude_from_capture: false, avoid_top_bar: true, top_bar_on_top: false, focus_minutes: 25, rest_minutes: 5, water_minutes: 45, serving_ml: 250, water_start: 9, water_end: 22, sit_remind: true, sit_minutes: 60, lunch_rest: true, lunch_start: 720, lunch_end: 810, mail_enabled: true, mail_sync_operations:false, mail_code_only_notifications: false, mail_code: true, mail_code_popup: false, mail_code_hide_seconds:60, mail_interval: 120, mail_ics: 15, ignored_mail_events: Vec::new(), calendar_prompt: true, calendar_auto_sync: true, clipboard_history: true, weather_city: String::new(), weather_position: None, weather_saved: Vec::new(), render_compat: false, render_compat_reason: String::new(), open_anim: OpenAnim::default(), hover_delay_ms: 200, phone_battery: false, netease_cdp_control: false, agent_hooks_enabled: false, notice_seconds: 10, otp_seconds: 90, notice_keep: true, auto_copy_otp: false, update_check: true, auto_update: false, battery_alert: 20, quota_alert: 20, notice_keywords: String::new(), quiet_minutes: 0, quiet_meeting: true, mail_filter: String::new() }
}
}

impl Settings {
    pub fn keywords(&self) -> Vec<&str> {
        self.notice_keywords.split([',','，']).map(str::trim).filter(|word|!word.is_empty()).collect()
    }

    pub fn low_battery_threshold(&self) -> Option<u8> {
        (self.battery_alert > 0).then(|| self.battery_alert.min(99) as u8)
    }
    pub fn avoids_top_bar(&self) -> bool { self.avoid_top_bar && !self.top_bar_on_top }

    pub(crate) fn performance_visible_metrics(&self) -> u16 {
        if self.performance_temperature {
            self.performance_metrics
        } else {
            self.performance_metrics & !crate::performance::Metric::TEMPERATURE_MASK
        }
    }

    /// 主窗口（灵动岛）的界面缩放倍率。
    pub fn island_scale(&self) -> f32 {
        island_size_value(self.island_size) as f32 / 100.0
    }

    /// 水平位置，-1..=1。
    pub fn island_offset_ratio(&self) -> f32 {
        self.island_offset.clamp(-ISLAND_OFFSET_MAX, ISLAND_OFFSET_MAX) as f32 / ISLAND_OFFSET_MAX as f32
    }

    pub fn clock_text(&self, clock: &str) -> String {
        use chrono::Timelike;
        let Ok(time) = chrono::NaiveTime::parse_from_str(clock, "%H:%M:%S").or_else(|_|chrono::NaiveTime::parse_from_str(clock,"%H:%M")) else { return if self.clock_seconds {"--:--:--"}else{"--:--"}.into(); };
        let (pm, hour) = time.hour12();
        let mut digits=if self.clock_12h {format!("{}:{:02}",hour,time.minute())}else{time.format("%H:%M").to_string()};
        if self.clock_seconds {digits.push_str(&format!(":{:02}",time.second()));}
        if self.language == Language::English && self.clock_period == 1 {
            let period = if pm { "PM" } else { "AM" };
            return format!("{digits} {period}");
        }
        let period=match self.clock_period {
            1=>if pm {"下午"}else{"上午"},
            2 if self.language == Language::English => match time.hour() {
                0..=5 => "Early morning", 6..=10 => "Morning", 11..=12 => "Noon",
                13..=16 => "Afternoon", 17..=18 => "Evening", _ => "Night",
            },
            2=>match time.hour() {0..=5=>"凌晨",6..=10=>"上午",11..=12=>"中午",13..=16=>"下午",17..=18=>"傍晚",_=>"晚上"},
            _=>return digits,
        };
        format!("{period} {digits}")
    }

    pub fn load() -> Self {
        let mut s = Self::default();
        let mut performance_temperature = None;
        for (k, v) in read_kv(&config_dir().join("settings.txt")) {
            match k.as_str() {
                "language" => s.language = Language::parse(&v),
                "open_anim" => s.open_anim = OpenAnim::parse(&v),
                "hover_delay_ms" => s.hover_delay_ms = v.parse::<u32>().unwrap_or(200).min(500),
                "phone_battery" => s.phone_battery = v != "0",
                "netease_cdp_control" => s.netease_cdp_control = v != "0",
                "agent_hooks_enabled" => s.agent_hooks_enabled = v != "0",
                "notice_seconds" => s.notice_seconds = v.parse::<u32>().unwrap_or(10).clamp(2,120),
                "otp_seconds" => s.otp_seconds = v.parse::<u32>().unwrap_or(90).clamp(10,300),
                "notice_keep" => {s.notice_keep = v != "0";s.notice_seconds = if s.notice_keep {10} else {4};},
                "auto_copy_otp" => s.auto_copy_otp = v != "0",
                "update_check" => s.update_check = v == "1",
                "auto_update" => s.auto_update = v == "1",
                "battery_alert" => s.battery_alert = match v.parse::<u32>().unwrap_or(20) { 0 => 0, 10 => 10, 30 => 30, _ => 20 },
                "notice_keywords" => s.notice_keywords = v.trim().to_string(),
                "quiet_minutes" => s.quiet_minutes = match v.parse::<u32>().unwrap_or(0) { 30 => 30, 60 => 60, 120 => 120, _ => 0 },
                "quiet_meeting" => s.quiet_meeting = v != "0",
                "quota_alert" => s.quota_alert = match v.parse::<u32>().unwrap_or(20) { 0 => 0, 10 => 10, 20 => 20, 30 => 30, _ => 20 },
                "mail_filter" => s.mail_filter = v.trim().to_string(),
                "settings_theme" => s.settings_theme=crate::settings_theme::SettingsTheme::parse(&v),
                "display_id" => s.display_id = v,
                "skin" => {
                    // 早期测试版把胶囊当作皮肤保存。
                    if v == "pill" { s.island_shape = IslandShape::Pill; }
                    s.skin = Skin::parse(&v);
                }
                "island_shape" => s.island_shape = IslandShape::parse(&v),
                "dock" => s.dock = Dock::parse(&v),
                "glass_blur" => s.glass_blur = v != "0",
                "liquid_theme" => s.liquid_theme = LiquidTheme::parse(&v),
                "liquid_morph" => s.liquid_morph = v.parse::<f32>().unwrap_or(1.0).clamp(0.0, 3.0),
                "liquid_prefer_dgpu" => s.liquid_prefer_dgpu = v != "0",
                "liquid_refract_px" => s.liquid_refract_px = v.parse::<f32>().unwrap_or(48.0).clamp(0.0, 120.0),
                "liquid_chroma_px" => s.liquid_chroma_px = v.parse::<f32>().unwrap_or(8.0).clamp(0.0, 30.0),
                "liquid_spring" => s.liquid_spring = v.parse::<f32>().unwrap_or(2.0).clamp(0.2, 3.0),
                "liquid_zeta" => s.liquid_zeta = v.parse::<f32>().unwrap_or(0.5).clamp(0.1, 1.0),
                "liquid_idle_fps" => s.liquid_idle_fps = v.parse::<u8>().unwrap_or(15).clamp(1, 30),
                "liquid_deep_sleep" => s.liquid_deep_sleep = v != "0",
                "liquid_shadow" => s.liquid_shadow = v != "0",
                "liquid_blur_px" => s.liquid_blur_px = v.parse::<f32>().unwrap_or(1.5).clamp(0.0, 20.0),
                "liquid_band_px" => s.liquid_band_px = v.parse::<f32>().unwrap_or(87.0).clamp(10.0, 140.0),
                "liquid_edge_w_px" => s.liquid_edge_w_px = v.parse::<f32>().unwrap_or(1.5).clamp(0.0, 4.0),
                "liquid_cursor_capture" => s.liquid_cursor_capture = v != "0",
                "liquid_edge_op" => s.liquid_edge_op = v.parse::<f32>().unwrap_or(0.90).clamp(0.0, 1.0),
                "liquid_light_mode" => s.liquid_light_mode = v.parse::<f32>().unwrap_or(0.0).clamp(0.0, 1.0),
                "island_size" => s.island_size = island_size_value(v.parse::<u32>().unwrap_or(100)),
                "island_offset" => s.island_offset = v.parse::<i32>().unwrap_or(0).clamp(-ISLAND_OFFSET_MAX, ISLAND_OFFSET_MAX),
                "oled_shift" => s.oled_shift = v != "0",
                "pet" => s.pet = v == "1" || v.eq_ignore_ascii_case("true"),
                "minimal" => s.minimal = v == "1" || v.eq_ignore_ascii_case("true"),
                "browser_minimal" => s.browser_minimal = v == "1",
                "avoid_browsers" => s.avoid_browsers = v != "0",
                "avoid_apps" => s.avoid_apps = serde_json::from_str(&v).unwrap_or_default(),
                "resident_order" => s.resident_order = crate::bar_layout::ResidentItem::parse_order(&v),
                "hide_page_arrows" => s.hide_page_arrows = v == "1",
                "page_order" => {
                    if let Ok(order)=v.split(',').map(str::parse::<usize>).collect::<Result<Vec<_>,_>>() {
                        if order.len()==11 && (0..11).all(|page|order.contains(&page)) {
                            s.page_order.copy_from_slice(&order);
                        } else if order.len()==8 && (0..8).all(|page|order.contains(&page)) {
                            // 旧配置里没有天气页：接在最后，其余顺序保持不变。
                            s.page_order[..8].copy_from_slice(&order);
                            s.page_order[8]=8;
                        }
                    }
                }
                "plugin_page_order" => {
                    let mut order: Vec<(String, usize)> = serde_json::from_str(&v).unwrap_or_default();
                    let mut seen = std::collections::HashSet::new();
                    order.retain(|(id, slot)| !id.is_empty() && *slot <= s.page_order.len() && seen.insert(id.clone()));
                    s.plugin_page_order = order;
                }
                "clock_period" => s.clock_period = v.parse::<u8>().ok().filter(|v|*v<=2).unwrap_or(0),
                "clock_12h" => s.clock_12h = v == "1",
                "clock_seconds" => s.clock_seconds = v == "1",
                "show_battery" => s.show_battery = v != "0",
                "show_bluetooth" => s.show_bluetooth = v != "0",
                "bluetooth_pinned" => s.bluetooth_pinned = serde_json::from_str(&v).unwrap_or_default(),
                "bluetooth_resident_style" => s.bluetooth_resident_style = v.parse().unwrap_or(s.bluetooth_resident_style),
                "bluetooth_resident_custom" => s.bluetooth_resident_custom = v != "0",
                "bluetooth_battery_notifications" => s.bluetooth_battery_notifications = v != "0",
                "performance_bar" => s.performance_bar = crate::performance::BarStyle::parse(&v),
                "performance_metrics" => s.performance_metrics = v.parse::<u16>().unwrap_or(s.performance_metrics) & 0x0fff,
                "show_performance" => s.show_performance = v != "0",
                "performance_temperature" => performance_temperature = Some(v == "1"),
                "performance_metric_order" => {
                    use crate::performance::Metric;
                    let mut seen = 0;
                    s.performance_metric_order = v.split(',')
                        .filter_map(|part| part.parse::<u16>().ok())
                        .filter_map(|bit| Metric::ALL.into_iter().find(|m| m.bit() == bit))
                        .filter(|m| {
                            let exists = seen & m.bit() != 0;
                            seen |= m.bit();
                            !exists
                        })
                        .collect();
                }
                "performance_view" => s.performance_view = crate::performance::View::parse(&v),
                "resident_date" => s.resident_date = ResidentDate::parse(&v),
                "show_page_shortcuts" => s.show_page_shortcuts = v != "0",
                "show_clock" => s.show_clock = v != "0",
                "show_weather" => s.show_weather = v != "0",
                "visible_pages" if (6..=11).contains(&v.len()) && v.bytes().all(|b| b==b'0' || b==b'1') => {
                    for (enabled,value) in s.visible_pages.iter_mut().zip(v.bytes()) { *enabled=value==b'1'; }
                    for (i,enabled) in s.visible_pages[v.len()..].iter_mut().enumerate(){*enabled=v.len()+i<9 && v.bytes().any(|b|b==b'1');}
                }
                "hidden_settings_pages" if v.len()<=s.hidden_settings_pages.len() && v.bytes().all(|b| b==b'0' || b==b'1') => {
                    for (hidden,value) in s.hidden_settings_pages.iter_mut().zip(v.bytes()) { *hidden=value==b'1'; }
                }
                "read_notifications" => s.read_notifications=v=="1",
                "wechat_notifications" => s.wechat_notifications=v=="1",
                "wecom_notifications" => s.wecom_notifications=v=="1",
                "feishu_notifications" => s.feishu_notifications=v=="1",
                "dingtalk_notifications" => s.dingtalk_notifications=v=="1",
                "wechat_tray_open" => s.wechat_tray_open=v=="1",
                "wechat_wake_method" => s.wechat_wake_method = WechatWakeMethod::parse(&v),
                "wechat_wake_shortcut" => s.wechat_wake_shortcut = v,
                "qq_only" => s.qq_only=v=="1",
                "notification_preview" => s.notification_preview=v=="1",
                "system_hud" => s.system_hud = v != "0",
                "input_language_hud" => s.input_language_hud = v != "0",
                "bluetooth_notifications" => s.bluetooth_notifications = v != "0",
                "notifications" => s.notifications = v != "0",
                "system_notify" => s.system_notify = v != "0",
                "sound" => s.sound = v == "1",
                "lyrics_enabled" => s.lyrics_enabled=v!="0",
                "island_lyrics" => s.island_lyrics=v=="1",
                "island_lyric_style" => s.island_lyric_style=v=="1",
                "expanded_lyric_style" => s.expanded_lyric_style=v=="1",
                "lyric_delay_ms" => s.lyric_delay_ms=v.parse::<i32>().unwrap_or(-350).clamp(-5000,5000),
                "hide_fullscreen" => s.hide_fullscreen = v != "0",
                "avoid_top_bar" => s.avoid_top_bar = v != "0",
                "top_bar_on_top" => s.top_bar_on_top = v == "1",
                "focus_minutes" => s.focus_minutes = v.parse::<u32>().unwrap_or(25).clamp(1, 180),
                "rest_minutes" | "short_minutes" => s.rest_minutes = v.parse::<u32>().unwrap_or(5).clamp(1, 60),
                "water_minutes" => s.water_minutes = v.parse::<u32>().unwrap_or(45).clamp(5, 180),
                "serving_ml" => s.serving_ml = v.parse::<u32>().unwrap_or(250).clamp(50, 1000),
                "water_start" => s.water_start = v.parse::<u32>().unwrap_or(9).min(23),
                "water_end" => s.water_end = v.parse::<u32>().unwrap_or(22).min(24),
                "sit_remind" => s.sit_remind = v != "0",
                "sit_minutes" => s.sit_minutes = v.parse::<u32>().unwrap_or(60).clamp(15, 180),
                "lunch_rest" => s.lunch_rest = v != "0",
                "lunch_start" => s.lunch_start = v.parse::<u32>().unwrap_or(720).min(1439),
                "lunch_end" => s.lunch_end = v.parse::<u32>().unwrap_or(810).min(1439),
                "mail_enabled" => s.mail_enabled = v != "0",
                "mail_sync_operations" => s.mail_sync_operations=v=="1",
                "mail_code_only_notifications" => s.mail_code_only_notifications = v == "1",
                "mail_code" => s.mail_code = v != "0",
                "mail_code_popup" => s.mail_code_popup = v == "1",
                "mail_code_hide_seconds" => s.mail_code_hide_seconds=v.parse::<u32>().unwrap_or(60).clamp(15,300),
                "mail_interval" => s.mail_interval = match v.parse::<u32>().unwrap_or(120) { 60 => 60, 300 => 300, _ => 120 },
                "ignored_mail_events" => s.ignored_mail_events = serde_json::from_str(&v).unwrap_or_default(),
                "mail_ics" => s.mail_ics = match v.parse::<u32>().unwrap_or(15) { 5 => 5, 30 => 30, _ => 15 },
                "calendar_prompt" => s.calendar_prompt = v != "0",
                "calendar_auto_sync" => s.calendar_auto_sync = v != "0",
                "clipboard_history" => s.clipboard_history = v != "0",
                "weather_city" => s.weather_city = v.trim().to_string(),
                "weather_position" => s.weather_position=serde_json::from_str::<Option<crate::weather::Position>>(&v).ok().flatten().filter(|p|p.valid()),
                "weather_saved" => s.weather_saved=serde_json::from_str::<Vec<crate::weather::Position>>(&v).unwrap_or_default().into_iter().filter(|p|p.valid()).collect(),
                "render_compat" => s.render_compat = v == "1",
                "render_compat_reason" => s.render_compat_reason = v.chars().filter(|c| !c.is_control()).take(200).collect(),
                _ => {}
            }
        }
        s.performance_temperature = performance_temperature
            .unwrap_or(s.performance_metrics & crate::performance::Metric::TEMPERATURE_MASK != 0);
        if !s.visible_pages.contains(&true) { s.visible_pages[0]=true; }
        for (hidden,enabled) in s.hidden_settings_pages.iter_mut().zip(s.visible_pages) {
            *hidden &= !enabled;
        }
        // 旧版只有一个指定城市：迁移进已保存列表，升级后下拉框里能直接看到它。
        if let Some(position)=s.weather_position.clone().filter(|p|p.label==s.weather_city) {
            if !s.weather_saved.contains(&position) {s.weather_saved.insert(0,position);}
        }
        s.weather_saved.dedup();s.weather_saved.truncate(crate::weather::MAX_CITIES);
        s
    }

    pub fn save(&self) {
        let _ = write_kv(
            &config_dir().join("settings.txt"),
            &[
                ("language".into(),self.language.key().into()),
                ("display_id".into(),self.display_id.clone()),
                ("skin".into(),self.skin.key().into()),
                ("island_shape".into(),self.island_shape.key().into()),
                ("dock".into(),self.dock.key().into()),
                ("glass_blur".into(),(self.glass_blur as u8).to_string()),
                ("liquid_theme".into(),self.liquid_theme.key().into()),
                ("liquid_morph".into(),format!("{:.2}",self.liquid_morph)),
                ("liquid_prefer_dgpu".into(),if self.liquid_prefer_dgpu {"1"}else{"0"}.into()),
                ("liquid_refract_px".into(),format!("{:.1}",self.liquid_refract_px)),
                ("liquid_chroma_px".into(),format!("{:.1}",self.liquid_chroma_px)),
                ("liquid_spring".into(),format!("{:.2}",self.liquid_spring)),
                ("liquid_zeta".into(),format!("{:.2}",self.liquid_zeta)),
                ("liquid_idle_fps".into(),self.liquid_idle_fps.to_string()),
                ("liquid_deep_sleep".into(),if self.liquid_deep_sleep {"1"}else{"0"}.into()),
                ("liquid_shadow".into(),if self.liquid_shadow {"1"}else{"0"}.into()),
                ("liquid_blur_px".into(),format!("{:.1}",self.liquid_blur_px)),
                ("liquid_band_px".into(),format!("{:.1}",self.liquid_band_px)),
                ("liquid_edge_w_px".into(),format!("{:.1}",self.liquid_edge_w_px)),
                ("liquid_cursor_capture".into(),(self.liquid_cursor_capture as u8).to_string()),
                ("liquid_edge_op".into(),format!("{:.2}",self.liquid_edge_op)),
                ("liquid_light_mode".into(),format!("{:.0}",self.liquid_light_mode)),
                ("island_size".into(),island_size_value(self.island_size).to_string()),
                ("island_offset".into(),self.island_offset.clamp(-ISLAND_OFFSET_MAX,ISLAND_OFFSET_MAX).to_string()),
                ("oled_shift".into(),(self.oled_shift as u8).to_string()),
                ("settings_theme".into(),self.settings_theme.key().into()),
                ("pet".into(), if self.pet { "1".to_string() } else { "0".to_string() }),
                ("minimal".into(), if self.minimal { "1".to_string() } else { "0".to_string() }),
                ("browser_minimal".into(), (self.browser_minimal as u8).to_string()),
                ("avoid_browsers".into(), (self.avoid_browsers as u8).to_string()),
                ("avoid_apps".into(), serde_json::to_string(&self.avoid_apps).unwrap_or_default()),
                ("visible_pages".into(), self.visible_pages.iter().map(|enabled|if *enabled {'1'}else{'0'}).collect()),
                ("hidden_settings_pages".into(), self.hidden_settings_pages.iter().map(|hidden|if *hidden {'1'}else{'0'}).collect()),
                ("page_order".into(),self.page_order.iter().map(usize::to_string).collect::<Vec<_>>().join(",")),
                ("plugin_page_order".into(),serde_json::to_string(&self.plugin_page_order).unwrap_or_default()),
                ("hide_page_arrows".into(), (self.hide_page_arrows as u8).to_string()),
                ("performance_temperature".into(),u8::from(self.performance_temperature).to_string()),
                ("performance_metric_order".into(),self.performance_metric_order.iter().map(|m| m.bit().to_string()).collect::<Vec<_>>().join(",")),
                ("resident_order".into(),self.resident_order.iter().map(crate::bar_layout::ResidentItem::key).collect::<Vec<_>>().join(",")),
                ("clock_period".into(), self.clock_period.to_string()),
                ("clock_12h".into(), (self.clock_12h as u8).to_string()),
                ("clock_seconds".into(), (self.clock_seconds as u8).to_string()),
                ("show_battery".into(), (self.show_battery as u8).to_string()),
                ("show_bluetooth".into(), (self.show_bluetooth as u8).to_string()),
                ("bluetooth_pinned".into(), serde_json::to_string(&self.bluetooth_pinned).unwrap_or_default()),
                ("bluetooth_resident_style".into(), self.bluetooth_resident_style.to_string()),
                ("bluetooth_resident_custom".into(), (self.bluetooth_resident_custom as u8).to_string()),
                ("bluetooth_battery_notifications".into(), (self.bluetooth_battery_notifications as u8).to_string()),
                ("performance_bar".into(), self.performance_bar.key().into()),
                ("performance_metrics".into(), self.performance_metrics.to_string()),
                ("show_performance".into(), (self.show_performance as u8).to_string()),
                ("performance_view".into(), self.performance_view.key().into()),
                ("resident_date".into(), self.resident_date.key().into()),
                ("show_page_shortcuts".into(), (self.show_page_shortcuts as u8).to_string()),
                ("show_clock".into(), (self.show_clock as u8).to_string()),
                ("show_weather".into(), (self.show_weather as u8).to_string()),
                ("read_notifications".into(),(self.read_notifications as u8).to_string()),
                ("wechat_notifications".into(),(self.wechat_notifications as u8).to_string()),
                ("wecom_notifications".into(),(self.wecom_notifications as u8).to_string()),
                ("feishu_notifications".into(),(self.feishu_notifications as u8).to_string()),
                ("dingtalk_notifications".into(),(self.dingtalk_notifications as u8).to_string()),
                ("wechat_tray_open".into(),(self.wechat_tray_open as u8).to_string()),
                ("wechat_wake_method".into(),self.wechat_wake_method.key().into()),
                ("wechat_wake_shortcut".into(),self.wechat_wake_shortcut.chars().filter(|c| !c.is_control()).collect()),
                ("qq_only".into(),(self.qq_only as u8).to_string()),
                ("notification_preview".into(),(self.notification_preview as u8).to_string()),
                ("system_hud".into(), (self.system_hud as u8).to_string()),
                ("input_language_hud".into(), (self.input_language_hud as u8).to_string()),
                ("bluetooth_notifications".into(), (self.bluetooth_notifications as u8).to_string()),
                ("notifications".into(), (self.notifications as u8).to_string()),
                ("system_notify".into(), (self.system_notify as u8).to_string()),
                ("sound".into(), (self.sound as u8).to_string()),
                ("lyrics_enabled".into(),(self.lyrics_enabled as u8).to_string()),
                ("island_lyrics".into(),(self.island_lyrics as u8).to_string()),
                ("island_lyric_style".into(),(self.island_lyric_style as u8).to_string()),
                ("expanded_lyric_style".into(),(self.expanded_lyric_style as u8).to_string()),
                ("lyric_delay_ms".into(),self.lyric_delay_ms.to_string()),
                ("hide_fullscreen".into(), (self.hide_fullscreen as u8).to_string()),
                ("avoid_top_bar".into(), (self.avoid_top_bar as u8).to_string()),
                ("top_bar_on_top".into(), (self.top_bar_on_top as u8).to_string()),
                ("focus_minutes".into(), self.focus_minutes.to_string()),
                ("rest_minutes".into(), self.rest_minutes.to_string()),
                ("water_minutes".into(), self.water_minutes.to_string()),
                ("serving_ml".into(), self.serving_ml.to_string()),
                ("water_start".into(), self.water_start.to_string()),
                ("water_end".into(), self.water_end.to_string()),
                ("sit_remind".into(), (self.sit_remind as u8).to_string()),
                ("sit_minutes".into(), self.sit_minutes.to_string()),
                ("lunch_rest".into(), (self.lunch_rest as u8).to_string()),
                ("lunch_start".into(), self.lunch_start.to_string()),
                ("lunch_end".into(), self.lunch_end.to_string()),
                ("mail_enabled".into(), (self.mail_enabled as u8).to_string()),
                ("mail_sync_operations".into(),(self.mail_sync_operations as u8).to_string()),
                ("mail_code_only_notifications".into(), (self.mail_code_only_notifications as u8).to_string()),
                ("mail_code".into(), (self.mail_code as u8).to_string()),
                ("mail_code_popup".into(), (self.mail_code_popup as u8).to_string()),
                ("mail_code_hide_seconds".into(), self.mail_code_hide_seconds.to_string()),
                ("mail_interval".into(), self.mail_interval.to_string()),
                ("mail_ics".into(), self.mail_ics.to_string()),
                ("ignored_mail_events".into(), serde_json::to_string(&self.ignored_mail_events).unwrap()),
                ("calendar_prompt".into(), (self.calendar_prompt as u8).to_string()),
                ("calendar_auto_sync".into(), (self.calendar_auto_sync as u8).to_string()),
                ("clipboard_history".into(), (self.clipboard_history as u8).to_string()),
                ("open_anim".into(),self.open_anim.key().into()),
                ("hover_delay_ms".into(),self.hover_delay_ms.to_string()),
                ("phone_battery".into(), (self.phone_battery as u8).to_string()),
                ("netease_cdp_control".into(), (self.netease_cdp_control as u8).to_string()),
                ("agent_hooks_enabled".into(), (self.agent_hooks_enabled as u8).to_string()),
                ("notice_seconds".into(), self.notice_seconds.to_string()),
                ("otp_seconds".into(), self.otp_seconds.to_string()),
                ("notice_keep".into(), (self.notice_keep as u8).to_string()),
                ("auto_copy_otp".into(), (self.auto_copy_otp as u8).to_string()),
                ("update_check".into(), (self.update_check as u8).to_string()),
                ("auto_update".into(), (self.auto_update as u8).to_string()),
                ("battery_alert".into(), self.battery_alert.to_string()),
                ("quota_alert".into(), self.quota_alert.to_string()),
                ("notice_keywords".into(), self.notice_keywords.clone()),
                ("quiet_minutes".into(), self.quiet_minutes.to_string()),
                ("quiet_meeting".into(), (self.quiet_meeting as u8).to_string()),
                ("mail_filter".into(), self.mail_filter.clone()),
                ("weather_city".into(), self.weather_city.clone()),
                ("weather_position".into(), serde_json::to_string(&self.weather_position).unwrap()),
                ("weather_saved".into(), serde_json::to_string(&self.weather_saved).unwrap()),
                ("render_compat".into(), (self.render_compat as u8).to_string()),
                ("render_compat_reason".into(), self.render_compat_reason.clone()),
            ],
        );
    }
}

#[derive(Clone, Debug, Default)]
pub struct TodoItem {
    pub text: String,
    /// 一次性待办：完成日期；每周重复：最近一次完成的日期（只算当天）。YYYY-MM-DD
    pub done_on: Option<String>,
    /// 本地日期与时间：YYYY-MM-DD HH:MM；每周重复只用其中的时间。
    pub due: Option<String>,
    pub reminded: bool,
    /// 每周重复：bit0 = 周一 … bit6 = 周日；0 = 不重复（一次性待办）。
    pub repeat: u8,
    /// 每周重复：当天已提醒的日期，第二天自动重新提醒。
    pub reminded_on: Option<String>,
}

pub const WEEKDAY_NAMES: [&str; 7] = ["一", "二", "三", "四", "五", "六", "日"];
const WEEKDAY_NAMES_ENGLISH: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];

pub(crate) fn weekday_names() -> &'static [&'static str; 7] {
    if crate::locale::is_english() { &WEEKDAY_NAMES_ENGLISH } else { &WEEKDAY_NAMES }
}
pub const REPEAT_ALL: u8 = 0b111_1111;
pub const REPEAT_WORKDAYS: u8 = 0b001_1111;
pub const REPEAT_WEEKEND: u8 = 0b110_0000;

fn weekday_bit(date: &str) -> Option<u8> {
    use chrono::Datelike;
    let day = chrono::NaiveDate::parse_from_str(date.get(..10)?, "%Y-%m-%d").ok()?;
    Some(1 << day.weekday().num_days_from_monday())
}

/// 「每天」「工作日」「周末」「每周一、三、五」。
pub fn repeat_label(mask: u8) -> String {
    match mask & REPEAT_ALL {
        0 => crate::tr!("不重复", "Does not repeat").into(),
        REPEAT_ALL => crate::tr!("每天", "Daily").into(),
        REPEAT_WORKDAYS => crate::tr!("工作日", "Weekdays").into(),
        REPEAT_WEEKEND => crate::tr!("周末", "Weekends").into(),
        mask => {
            let days: Vec<&str> = (0..7).filter(|i| mask & (1 << i) != 0).map(|i| weekday_names()[i]).collect();
            crate::tr!("每周{}", "Every {}"; days.join(crate::tr!("、", ", ")))
        }
    }
}

/// 列表里的短标签：「每天」「工作日」「周末」「周一三五」。
pub fn repeat_tag(mask: u8) -> String {
    match mask & REPEAT_ALL {
        0 => String::new(),
        REPEAT_ALL => crate::tr!("每天", "Daily").into(),
        REPEAT_WORKDAYS => crate::tr!("工作日", "Weekdays").into(),
        REPEAT_WEEKEND => crate::tr!("周末", "Weekends").into(),
        mask => {
            let days: Vec<&str> = (0..7).filter(|i| mask & (1 << i) != 0).map(|i| weekday_names()[i]).collect();
            crate::tr!("周{}", "{}"; days.join(crate::tr!("", "/")))
        }
    }
}

impl TodoItem {
    pub fn new(text: impl Into<String>) -> Self {
        Self { text: text.into(), ..Self::default() }
    }

    pub fn is_repeating(&self) -> bool { self.repeat & REPEAT_ALL != 0 }

    /// 这一天是否要做：一次性待办每天都显示；重复待办只在选中的星期几显示。
    pub fn scheduled_on(&self, today: &str) -> bool {
        !self.is_repeating() || weekday_bit(today).is_some_and(|bit| self.repeat & bit != 0)
    }

    /// 今天是否已完成：重复待办第二天自动变回未完成。
    pub fn done_for(&self, today: &str) -> bool {
        if self.is_repeating() { self.done_on.as_deref() == Some(today) } else { self.done_on.is_some() }
    }

    /// 勾选 / 取消勾选。
    pub fn toggle(&mut self, today: &str) {
        self.done_on = if self.done_for(today) { None } else { Some(today.to_string()) };
    }

    /// `now` 为 `YYYY-MM-DD HH:MM`。一次性待办按完整时间提醒一次；
    /// 重复待办在每个选中的日子到点提醒一次。
    pub fn reminder_due(&self, now: &str) -> bool {
        let Some(due) = self.due.as_deref() else { return false; };
        let today = now.get(..10).unwrap_or("");
        if self.done_for(today) { return false; }
        if !self.is_repeating() { return !self.reminded && due <= now; }
        let (Some(at), Some(clock)) = (due.get(11..16), now.get(11..16)) else { return false; };
        self.scheduled_on(today) && self.reminded_on.as_deref() != Some(today) && at <= clock
    }

    pub fn mark_reminded(&mut self, now: &str) {
        if self.is_repeating() { self.reminded_on = now.get(..10).map(str::to_string); } else { self.reminded = true; }
    }

    /// 悬停提示里的提醒说明。
    pub fn reminder_text(&self) -> Option<String> {
        let due = self.due.as_deref()?;
        Some(if self.is_repeating() { format!("{} {}", repeat_label(self.repeat), due.get(11..16).unwrap_or(due)) } else { due.to_string() })
    }
}

#[derive(Clone, Debug, Default)]
pub struct TodoList {
    pub items: Vec<TodoItem>,
}

impl TodoList {
    pub fn load() -> Self {
        fs::read_to_string(config_dir().join("todo.txt")).map(|text| Self::parse(&text)).unwrap_or_default()
    }

    pub fn parse(text: &str) -> Self {
        let mut list = Self::default();
        {
            for line in text.lines() {
                if line.trim().is_empty() {
                    continue;
                }
                // 格式：<x 或 o>|<完成日期或 ->|正文；也接受纯文本行（视为未完成）
                if !line.contains('|') {
                    list.items.push(TodoItem::new(line.trim()));
                    continue;
                }
                // 每周重复的标记写成 `r<星期位>`（旧版本读到会当作未完成的普通待办）。
                let mut parts = line.splitn(3, '|');
                let flag = parts.next().unwrap_or("o");
                let when = parts.next().unwrap_or("-");
                let raw = parts.next().unwrap_or("").trim();
                let repeat = flag.strip_prefix('r').and_then(|bits| bits.parse::<u8>().ok()).unwrap_or(0) & REPEAT_ALL;
                let (due, reminded_field, text) = if let Some(rest) = raw.strip_prefix("@due:") {
                    let mut fields = rest.splitn(3, '|');
                    let due = fields.next().unwrap_or("").to_string();
                    let reminded = fields.next().unwrap_or("0").to_string();
                    (Some(due), reminded, fields.next().unwrap_or("").to_string())
                } else { (None, "0".to_string(), raw.to_string()) };
                if text.is_empty() {
                    continue;
                }
                let done = (flag == "x" || repeat != 0) && when != "-";
                list.items.push(TodoItem {
                    text, due, repeat,
                    reminded: repeat == 0 && reminded_field == "1",
                    reminded_on: (repeat != 0 && reminded_field.len() == 10).then_some(reminded_field),
                    done_on: done.then(|| when.to_string()),
                });
            }
        }
        list
    }

    pub fn save(&self) {
        let body = self.serialize();
        let path = config_dir().join("todo.txt");
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let _ = atomic_write(&path, body.as_bytes());
    }

    pub fn serialize(&self) -> String {
        self
            .items
            .iter()
            .map(|i| {
                let state = if i.is_repeating() {
                    format!("r{}|{}", i.repeat & REPEAT_ALL, i.done_on.as_deref().unwrap_or("-"))
                } else {
                    i.done_on.as_ref().map(|d| format!("x|{d}")).unwrap_or_else(|| "o|-".into())
                };
                let text = i.text.replace(['\n', '\r'], " ");
                let reminded = if i.is_repeating() { i.reminded_on.clone().unwrap_or_else(|| "0".into()) } else { (i.reminded as u8).to_string() };
                match &i.due {
                    Some(due) => format!("{state}|@due:{due}|{reminded}|{text}\n"),
                    None => format!("{state}|{text}\n"),
                }
            })
            .collect()
    }


    /// 今天要做的待办（不在今天的重复待办除外）中，(已完成, 总数)。
    pub fn progress(&self, today: &str) -> (usize, usize) {
        let scheduled = self.items.iter().filter(|i| i.scheduled_on(today));
        let (mut done, mut total) = (0, 0);
        for item in scheduled { total += 1; if item.done_for(today) { done += 1; } }
        (done, total)
    }

    /// 今天未完成在前，其他日期的未完成其次，已完成沉底；原始存储顺序不变。
    pub fn display_order(&self, today: &str) -> Vec<usize> {
        let mut order:Vec<_>=(0..self.items.len()).collect();
        order.sort_by_key(|&i|{let item=&self.items[i];(item.done_for(today),!item.scheduled_on(today))});
        order
    }
}

#[derive(Clone, Debug)]
pub struct Water {
    pub bottle_ml: u32,
    pub goal_ml: u32,
    pub start_day: String,
    pub drunk_ml: u32,
    pub refills: u32,
    /// 每小时饮水量（ml），给饮水页的柱状图用。
    pub hours: [u32; 24],
    /// 定时提醒开关。
    pub remind: bool,
}

impl Default for Water {
    fn default() -> Self {
        Self { bottle_ml: 2000, goal_ml: 2000, start_day: String::new(), drunk_ml: 0, refills: 0, hours: [0; 24], remind: true }
    }
}

impl Water {
    /// `water.txt` 只写原工具已知的三个键；复刻版新增的进度键写到 `water-extra.txt`，
    /// 避免给原工具的文件引入未知键。
    pub fn load(today: &str) -> Self {
        let mut w = Self::default();
        for (k, v) in read_kv(&config_dir().join("water.txt")) {
            match k.as_str() {
                "bottle" => w.bottle_ml = v.parse::<f32>().map(|x| x as u32).unwrap_or(2000),
                "goal" => w.goal_ml = v.parse().unwrap_or(2000),
                "start" => w.start_day = v,
                _ => {}
            }
        }
        for (k, v) in read_kv(&config_dir().join("water-extra.txt")) {
            match k.as_str() {
                "drunk" => w.drunk_ml = v.parse().unwrap_or(0),
                "refills" => w.refills = v.parse().unwrap_or(0),
                "remind" => w.remind = v != "0",
                "hours" => {
                    for (i, x) in v.split(',').take(24).enumerate() {
                        w.hours[i] = x.trim().parse().unwrap_or(0);
                    }
                }
                _ => {}
            }
        }
        w.goal_ml=w.goal_ml.clamp(500,6000);
        w.bottle_ml=w.bottle_ml.clamp(50,6000);
        if w.start_day != today {
            // 跨天重置，与原工具 start= 字段语义一致
            w.start_day = today.to_string();
            w.drunk_ml = 0;
            w.refills = 0;
            w.hours = [0; 24];
            w.save();
        }
        w
    }

    pub fn save(&self) {
        let _ = write_kv(
            &config_dir().join("water.txt"),
            &[
                ("bottle".into(), self.bottle_ml.to_string()),
                ("goal".into(), self.goal_ml.to_string()),
                ("start".into(), self.start_day.clone()),
            ],
        );
        let _ = write_kv(
            &config_dir().join("water-extra.txt"),
            &[
                ("drunk".into(), self.drunk_ml.to_string()),
                ("refills".into(), self.refills.to_string()),
                ("remind".into(), if self.remind { "1".into() } else { "0".into() }),
                (
                    "hours".into(),
                    self.hours.iter().map(|h| h.to_string()).collect::<Vec<_>>().join(","),
                ),
            ],
        );
    }

    /// 喝一口：计入总量与当前小时。
    pub fn drink(&mut self, ml: u32, hour: usize) {
        let total=self.drunk_ml.saturating_add(ml).min(self.goal_ml.max(ml).saturating_mul(4));
        let added=total.saturating_sub(self.drunk_ml);
        self.drunk_ml=total;
        self.hours[hour.min(23)]=self.hours[hour.min(23)].saturating_add(added);
        self.save();
    }

    pub fn percent(&self) -> f32 {
        if self.goal_ml == 0 {
            0.0
        } else {
            (self.drunk_ml as f32 / self.goal_ml as f32 * 100.0).min(100.0)
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Shelf {
    pub items: Vec<PathBuf>,
}

impl Shelf {
    pub fn load() -> Self {
        let mut s = Self::default();
        if let Ok(text) = fs::read_to_string(config_dir().join("shelf.txt")) {
            for line in text.lines() {
                let p = PathBuf::from(line.trim());
                if !line.trim().is_empty() && !s.items.contains(&p) {
                    s.items.push(p);
                }
            }
        }
        s
    }

    pub fn save(&self) {
        let body: String = self
            .items
            .iter()
            .map(|p| format!("{}\n", p.display()))
            .collect();
        let path = config_dir().join("shelf.txt");
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let _ = atomic_write(&path, body.as_bytes());
    }

    /// 原工具的做法：记录文件所在位置，不复制文件本体（官网说明
    /// "the shelf remembers where your files live"）。
    pub fn add(&mut self, src: &Path) -> std::io::Result<()> {
        if !src.exists() { return Err(std::io::Error::new(std::io::ErrorKind::NotFound, "文件不存在")); }
        if !self.items.iter().any(|p| p == src) {
            self.items.push(src.to_path_buf());
            self.save();
        }
        Ok(())
    }

    pub fn remove(&mut self, p: &Path) {
        self.items.retain(|item| item != p);
        self.save();
    }

    pub fn clear(&mut self) {
        self.items.clear();
        self.save();
    }
}

pub fn human_size(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    let b = bytes as f64;
    if b >= KB * KB * KB {
        format!("{:.1} GB", b / (KB * KB * KB))
    } else if b >= KB * KB {
        format!("{:.1} MB", b / (KB * KB))
    } else if b >= KB {
        format!("{:.1} KB", b / KB)
    } else {
        format!("{bytes} B")
    }
}

// —— 自定义构建：外部配置类型与工具（PhoneApps / MAA / 浏览器桥 / 限长读取）——

pub(crate) const MAX_JSON_BYTES: u64 = 1_048_576;

pub(crate) fn read_capped(path:&Path,max:u64)->Option<Vec<u8>> {
    let meta=fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len()>max {return None;}
    fs::read(path).ok()
}

pub(crate) fn read_json_renaming_bad(path:&Path,max:u64)->Option<serde_json::Value> {
    let raw=read_capped(path,max)?;
    match serde_json::from_slice::<serde_json::Value>(&raw) {
        Ok(value)=>Some(value),
        Err(_)=>{
            // 固定名在第二次损坏时会撞车：部分平台 rename 还会直接替换目标，
            // 那样前一次的证据就没了。逐个找没被占用的名字，显式判存在再搬。
            let mut moved=false;
            for n in 0..64 {
                let mut bad=path.as_os_str().to_owned();
                bad.push(format!(".bad.{n}"));
                let target=PathBuf::from(bad);
                if target.exists(){continue;}
                if fs::rename(path,&target).is_ok(){moved=true;break;}
            }
            if !moved {
                // 实在移不走（文件被占用等），至少留一份副本，不让内容被覆盖得无影无踪。
                let mut bad=path.as_os_str().to_owned();
                bad.push(format!(".bad.copy.{}",std::process::id()));
                let _=fs::copy(path,PathBuf::from(bad));
            }
            None
        }
    }
}

pub struct NoticeRules {
    pub items: Vec<(String, String)>,
    compiled: Vec<(regex::Regex, String)>,
    modified: Option<std::time::SystemTime>,
}

impl Default for NoticeRules {
    fn default() -> Self {
        Self { items: Vec::new(), compiled: Vec::new(), modified: None }
    }
}

impl NoticeRules {
    pub fn path() -> PathBuf { config_dir().join("notice-rules.json") }

    pub fn load() -> Self {
        let mut rules = Self::default();
        rules.reload();
        rules
    }

    pub fn reload(&mut self) {
        let path = Self::path();
        self.modified = fs::metadata(&path).and_then(|m| m.modified()).ok();
        let Some(raw) = read_capped(&path, MAX_JSON_BYTES) else {
            self.items.clear();
            self.compiled.clear();
            return;
        };
        let Ok(text)=std::str::from_utf8(&raw) else{return;};
        self.parse(text);
    }

    /// 从 JSON 字节解析规则（reload 与单测共用）：正则写错的那条跳过，不影响其它规则。
    fn parse(&mut self, raw: &str) {
        let Ok(json) = serde_json::from_str::<serde_json::Value>(raw) else { return; };
        self.items = json.as_array().into_iter().flatten().filter_map(|rule| {
            Some((rule.get("pattern")?.as_str()?.to_owned(), rule.get("action")?.as_str()?.to_lowercase()))
        }).collect();
        self.compiled = self.items.iter().filter_map(|(pattern, action)| {
            regex::Regex::new(&format!("(?i){pattern}")).ok().map(|re| (re, action.clone()))
        }).collect();
    }

    /// 文件改动约 1 秒内生效，不用重启。
    pub fn reload_if_changed(&mut self) {
        let now = fs::metadata(Self::path()).and_then(|m| m.modified()).ok();
        if now != self.modified { self.reload(); }
    }

    /// 是否有任一条「动作 = action」的规则命中文本。
    pub fn hits(&self, text: &str, action: &str) -> bool {
        if text.is_empty() { return false; }
        self.compiled.iter().any(|(re, act)| act == action && re.is_match(text))
    }

}

/// 名单默认为空：没有内置种子，`phone-apps.json` 不存在时也不再自动写盘 ——
/// 想加条目直接编辑 JSON（或设置页「添加 App」）。名单未命中时由
/// `system::phone_app` 按来电/短信特征与短名兜底判定。
#[derive(Default)]
pub struct PhoneApps {
    pub items:Vec<(String,String,bool)>,
    #[cfg(not(test))]
    modified:Option<std::time::SystemTime>,
}
impl PhoneApps {
    fn path()->PathBuf{config_dir().join("phone-apps.json")}
    #[cfg(not(test))]
    fn read_items(path:&Path)->Option<Vec<(String,String,bool)>>{
        let raw=read_capped(path,MAX_JSON_BYTES)?;
        let json=serde_json::from_slice::<serde_json::Value>(&raw).ok()?;
        let items:Vec<_>=json.as_array()?.iter().filter_map(|a|{
            let name=a.get("name")?.as_str()?.to_owned();
            let label=a.get("label").and_then(|v|v.as_str()).map(|s|s.to_owned()).unwrap_or_else(||name.clone());
            let allow=a.get("allow")?.as_bool()?;
            Some((name,label,allow))
        }).collect();
        if items.is_empty(){None}else{Some(items)}
    }
    pub fn load()->Self{
        #[cfg(test)]
        { return Self::default(); }
        #[cfg(not(test))]
        {
            let path=Self::path();
            let mut this=Self::default();
            if let Ok(meta)=fs::metadata(&path){
                this.modified=meta.modified().ok();
                if let Some(items)=Self::read_items(&path){this.items=items;}
            }
            this
        }
    }
    pub fn save(&self){
        let list:Vec<_>=self.items.iter().map(|(name,label,allow)|serde_json::json!({"name":name,"label":label,"allow":allow})).collect();
        let path=Self::path();
        if let Some(parent)=path.parent(){let _=fs::create_dir_all(parent);}
        if let Ok(data)=serde_json::to_vec_pretty(&list){let _=atomic_write(&path,&data);}
    }
    /// 配置文件改动后自动重载；测试构建不读盘。
    pub fn reload_if_changed(&mut self){
        #[cfg(test)]
        { return; }
        #[cfg(not(test))]
        {
            let path=Self::path();
            let Ok(meta)=fs::metadata(&path) else{return};
            let Ok(modified)=meta.modified() else{return};
            if self.modified==Some(modified){return;}
            self.modified=Some(modified);
            if let Some(items)=Self::read_items(&path){self.items=items;}
        }
    }
    pub fn lookup(&self,head:&str)->Option<(String,bool)>{
        self.items.iter().find(|(name,_,_)|head.contains(name.as_str()))
            .map(|(_,label,allow)|(label.clone(),*allow))
    }
    /// 检测到新通知来源时自动登记：名单里没有同名项就加一条（label=name、allow=true），
    /// 返回是否真的加了。加完由调用方 save()。按 name 精确匹配，避免 contains 误判。
    pub fn add_if_missing(&mut self,name:&str)->bool{
        if name.is_empty(){return false;}
        if self.items.iter().any(|(n,_,_)|n==name){return false;}
        self.items.push((name.to_string(),name.to_string(),true));
        true
    }
}

#[derive(serde::Serialize, serde::Deserialize, Clone, PartialEq, Debug)]
pub struct BridgePrefs {
    /// 下载完成后绿色胶囊的显示秒数（3..=60）。
    pub done_seconds: u32,
    /// 小于该大小（MB）的下载不显示进度胶囊、只在完成时提示；0 = 全部显示进度。
    pub min_progress_mb: u32,
}

impl Default for BridgePrefs {
    fn default() -> Self {
        Self { done_seconds: 12, min_progress_mb: 0 }
    }
}

impl BridgePrefs {
    #[cfg(not(test))]
    fn path() -> PathBuf { config_dir().join("bridge.json") }

    pub fn load() -> Self {
        #[cfg(test)]
        { return Self::default(); }
        #[cfg(not(test))]
        {
            let path = Self::path();
            let Some(raw) = read_capped(&path, MAX_JSON_BYTES) else { return Self::default(); };
            let Ok(prefs) = serde_json::from_slice::<Self>(&raw) else { return Self::default(); };
            let mut prefs = prefs;
            prefs.done_seconds = prefs.done_seconds.clamp(3, 60);
            prefs.min_progress_mb = prefs.min_progress_mb.min(500);
            prefs
        }
    }

    pub fn save(&self) {
        #[cfg(not(test))]
        {
            let path = Self::path();
            if let Some(parent) = path.parent() {
                let _ = fs::create_dir_all(parent);
            }
            let Ok(body) = serde_json::to_vec_pretty(self) else { return };
            let _ = atomic_write(&path, &body);
        }
    }
}

/// MAA 偏好：程序路径、日志目录、通知开关与常驻进度胶囊。
///
/// 只在设置页「MAA」分组可改；「MAA 通知」未开启时整页不可操作（由设置页判断）。
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct MaaPrefs {
    /// 任务链开始/完成提示。
    pub notify_chain: bool,
    /// 公招刷出 4 星以上 tag 时提示。
    pub notify_recruit_star: bool,
    /// 出错提示。
    pub notify_error: bool,
    /// 任务运行时在岛上常驻一条进度胶囊（像下载那样填满）。
    pub resident_progress: bool,
    /// 提示停留秒数（4..=30）。
    pub seconds: u32,
    /// MAA 可执行文件路径（空 = 用通知名单里登记的那份）。
    pub exe_path: String,
    /// MAA 日志目录（空 = 从 MAA 可执行文件自动推导 <MAA目录>\debug）。
    pub log_dir: String,
}

impl Default for MaaPrefs {
    fn default() -> Self {
        Self { notify_chain: true, notify_recruit_star: true, notify_error: true, resident_progress: true, seconds: 8, exe_path: String::new(), log_dir: String::new() }
    }
}

impl MaaPrefs {
    #[cfg(not(test))]
    fn path() -> PathBuf { config_dir().join("maa.json") }

    pub fn load() -> Self {
        #[cfg(test)]
        { return Self::default(); }
        #[cfg(not(test))]
        {
            let Some(raw) = read_capped(&Self::path(), MAX_JSON_BYTES) else { return Self::default(); };
            let Ok(mut prefs) = serde_json::from_slice::<Self>(&raw) else { return Self::default(); };
            prefs.seconds = prefs.seconds.clamp(4, 30);
            prefs
        }
    }

    pub fn save(&self) {
        #[cfg(not(test))]
        {
            let path = Self::path();
            if let Some(parent) = path.parent() {
                let _ = fs::create_dir_all(parent);
            }
            let Ok(body) = serde_json::to_vec_pretty(self) else { return };
            let _ = atomic_write(&path, &body);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::LiquidTheme;

    #[test]
    fn liquid_theme_tone_thresholds_match_wcag_hysteresis(){
        assert_eq!(LiquidTheme::Auto.target_tone(0.74,0.0),1.0);
        assert_eq!(LiquidTheme::Auto.target_tone(0.60,1.0),0.0);
        assert_eq!(LiquidTheme::Auto.target_tone(0.67,0.3),0.3,"滞回带内保持当前材质");
        assert_eq!(LiquidTheme::Dark.target_tone(0.99,1.0),0.0);
        assert_eq!(LiquidTheme::Light.target_tone(0.01,0.0),1.0);
    }

    #[test]
    fn bottom_dock_is_horizontal_not_side() {
        // 底部停靠是横向的（向上展开）；只有左右才是竖向胶囊。
        assert!(!Dock::Top.is_side());
        assert!(!Dock::Bottom.is_side());
        assert!(Dock::Left.is_side());
        assert!(Dock::Right.is_side());
    }
    use crate::anim::Spring;

    #[test]
    fn config_key_roundtrip_and_unknown_falls_back() {
        for style in OpenAnim::ALL {
            assert_eq!(OpenAnim::parse(style.key()), style);
            assert!(!style.label().is_empty());
            assert!(!style.description().is_empty());
        }
        assert_eq!(OpenAnim::parse(""), OpenAnim::Elastic);
        assert_eq!(OpenAnim::parse("whatever"), OpenAnim::Elastic);
        assert_eq!(OpenAnim::default(), OpenAnim::Elastic, "旧配置文件没有这个键时保持官方手感");
    }

    #[test]
    fn performance_temperature_preserves_legacy_selection_and_saves_disabled_state() {
        use crate::performance::Metric;
        let _guard = crate::ui_tests::ENV_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        let dir = std::env::temp_dir().join(format!("daozai-temperature-settings-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.txt");
        let previous = std::env::var_os("DAOZAI_DATA_DIR");
        std::env::set_var("DAOZAI_DATA_DIR", &dir);

        fs::write(&path, "performance_metrics=7\n").unwrap();
        let disabled_by_default = Settings::load();
        let selected = Metric::Cpu.bit() | Metric::TEMPERATURE_MASK;
        fs::write(&path, format!("performance_metrics={selected}\n")).unwrap();
        let legacy = Settings::load();
        let mut settings = legacy.clone();
        settings.performance_temperature = false;
        settings.save();
        let disabled = Settings::load();

        match previous {
            Some(previous) => std::env::set_var("DAOZAI_DATA_DIR", previous),
            None => std::env::remove_var("DAOZAI_DATA_DIR"),
        }
        fs::remove_file(path).unwrap();
        fs::remove_dir(dir).unwrap();

        assert!(!Settings::default().performance_temperature);
        assert!(!disabled_by_default.performance_temperature);
        assert!(legacy.performance_temperature);
        assert_eq!(legacy.performance_visible_metrics(), selected);
        assert!(!disabled.performance_temperature);
        assert_eq!(disabled.performance_metrics, selected);
        assert_eq!(disabled.performance_visible_metrics(), Metric::Cpu.bit());
    }

    #[test]
    fn wechat_wake_shortcut_validates_the_whole_combination() {
        let shortcut = WechatWakeShortcut::parse(" ctrl ＋ Alt + w ").unwrap();
        assert_eq!(shortcut.modifiers, WechatWakeShortcut::CTRL | WechatWakeShortcut::ALT);
        assert_eq!(shortcut.key, u16::from(b'W'));
        assert_eq!(WechatWakeShortcut::parse("Shift+F1").unwrap().key, 0x70);
        for invalid in ["", "W", "Ctrl+Ctrl+W", "Ctrl++W", "Alt+F4", "Win+W", "Alt+F13"] {
            assert!(WechatWakeShortcut::parse(invalid).is_none(), "{invalid}");
        }
    }

    #[test]
    fn wechat_wake_method_preserves_existing_tray_preference() {
        let _guard = crate::ui_tests::ENV_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        let dir = std::env::temp_dir().join(format!("daozai-wechat-wake-settings-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.txt");
        let previous = std::env::var_os("DAOZAI_DATA_DIR");
        std::env::set_var("DAOZAI_DATA_DIR", &dir);

        fs::write(&path, "wechat_tray_open=0\n").unwrap();
        let legacy_off = Settings::load();
        fs::write(&path, "wechat_tray_open=1\n").unwrap();
        let mut settings = Settings::load();
        let legacy_on = settings.wechat_tray_open && settings.wechat_wake_method == WechatWakeMethod::Tray;
        settings.wechat_wake_method = WechatWakeMethod::Shortcut;
        settings.wechat_wake_shortcut = "Ctrl+Alt+W".into();
        settings.save();
        let reloaded = Settings::load();

        if let Some(previous) = previous {
            std::env::set_var("DAOZAI_DATA_DIR", previous);
        } else {
            std::env::remove_var("DAOZAI_DATA_DIR");
        }
        fs::remove_file(path).unwrap();
        fs::remove_dir(dir).unwrap();

        assert!(!legacy_off.wechat_tray_open);
        assert_eq!(legacy_off.wechat_wake_method, WechatWakeMethod::Tray);
        assert!(legacy_on && reloaded.wechat_tray_open);
        assert_eq!(reloaded.wechat_wake_method, WechatWakeMethod::Shortcut);
        assert_eq!(reloaded.wechat_wake_shortcut, "Ctrl+Alt+W");
    }

#[cfg(feature = "__upstream_tests_off__")]
    #[test]
    fn capture_exclusion_defaults_to_disabled_and_round_trips() {
        let _guard = crate::ui_tests::ENV_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        let nonce = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let dir = std::env::temp_dir().join(format!("daozai-capture-settings-{}-{nonce}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let path = dir.join("settings.txt");
        fs::write(&path, b"hide_fullscreen=0\n").unwrap();

        let previous = std::env::var_os("DAOZAI_DATA_DIR");
        std::env::set_var("DAOZAI_DATA_DIR", &dir);
        let mut settings = Settings::load();
        let legacy_disabled = !settings.exclude_from_capture && !settings.hide_fullscreen;
        settings.exclude_from_capture = true;
        settings.save();
        let enabled = Settings::load();
        settings.exclude_from_capture = false;
        settings.save();
        let disabled = Settings::load();
        match previous {
            Some(previous) => std::env::set_var("DAOZAI_DATA_DIR", previous),
            None => std::env::remove_var("DAOZAI_DATA_DIR"),
        }
        fs::remove_file(path).unwrap();
        fs::remove_dir(dir).unwrap();

        assert!(!Settings::default().exclude_from_capture);
        assert!(legacy_disabled);
        assert!(enabled.exclude_from_capture && !enabled.hide_fullscreen);
        assert!(!disabled.exclude_from_capture && !disabled.hide_fullscreen);
    }

    #[test]
    fn valid_params_and_instant_needs_no_spring() {
        assert!(OpenAnim::Instant.tuning().is_none());
        for style in OpenAnim::ALL {
            let Some(t) = style.tuning() else { continue; };
            for (k, zeta) in [t.open_w, t.open_h, t.close] {
                assert!(k > 0.0 && zeta > 0.0 && zeta <= 1.0, "{style:?} 参数越界: {k}/{zeta}");
            }
        }
    }

    #[test]
    fn motion_curves_differ_and_converge() {
        let mut results = Vec::new();
        for style in OpenAnim::ALL {
            let Some(t) = style.tuning() else { continue; };
            let mut spring = Spring::new(143.0, t.open_w.0, t.open_w.1);
            spring.target = 419.0;
            let (mut peak, mut frames) = (143.0f32, 0usize);
            loop {
                spring.step(1.0 / 60.0);
                peak = peak.max(spring.pos);
                frames += 1;
                if (spring.pos - 419.0).abs() < 0.5 && spring.vel.abs() < 0.5 { break; }
                assert!(frames < 600, "{style:?} 没有收敛");
            }
            results.push((style, frames, peak));
        }
        let peak_of = |style| results.iter().find(|r| r.0 == style).unwrap().2;
        let frames_of = |style| results.iter().find(|r| r.0 == style).unwrap().1;
        assert!(peak_of(OpenAnim::Elastic) > 419.0, "弹性要有过冲");
        assert!(peak_of(OpenAnim::Snappy) > peak_of(OpenAnim::Elastic), "轻快回弹更明显");
        assert!(peak_of(OpenAnim::Smooth) <= 419.5, "平滑不该过冲");
        assert!(peak_of(OpenAnim::Gentle) <= 419.5, "柔和不该过冲");
        assert!(frames_of(OpenAnim::Snappy) < frames_of(OpenAnim::Gentle), "轻快应比柔和更快到位");
    }
    use super::*;

    #[test]
    fn island_appearance_values_are_normalized() {
        assert_eq!(island_size_value(100), 100);
        assert_eq!(island_size_value(10), ISLAND_SIZE_MIN);
        assert_eq!(island_size_value(999), ISLAND_SIZE_MAX);
        assert_eq!(island_size_value(113), 115);
        assert_eq!(island_size_value(112), 110);
        for skin in Skin::ALL { assert_eq!(Skin::parse(skin.key()), skin); }
        assert_eq!(Skin::parse("unknown"), Skin::Classic);
        assert_eq!(Skin::parse("glass"), Skin::GlassDark, "旧版本保存的毛玻璃即深色毛玻璃");
        for shape in IslandShape::ALL { assert_eq!(IslandShape::parse(shape.key()), shape); }
        assert_eq!(Settings::default().island_shape, IslandShape::Notch);
        let mut s = Settings::default();
        assert_eq!((s.skin, s.glass_blur, s.island_scale(), s.island_offset_ratio()), (Skin::Classic, true, 1.0, 0.0));
        s.island_size = 125; s.island_offset = -250;
        assert_eq!((s.island_scale(), s.island_offset_ratio()), (1.25, -1.0));
    }

    #[test]
    fn quality_save_preserves_neighbor_and_cleans_failed_writes() {
        let dir=std::env::temp_dir().join(format!("daozai-quality-save-{}",std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path=dir.join("settings.txt");let neighbor=dir.join("settings.tmp");
        fs::write(&neighbor,b"other data").unwrap();
        let saved=atomic_write(&path,b"settings");
        let untouched=fs::read(&neighbor).ok()==Some(b"other data".to_vec());
        let blocked=dir.join("blocked.txt");fs::create_dir_all(&blocked).unwrap();
        assert!(atomic_write(&blocked,b"cannot replace directory").is_err());
        let leftovers=fs::read_dir(&dir).unwrap().flatten().filter(|e|e.path()!=path && e.path()!=neighbor && e.path()!=blocked).count();
        let failed_tmp=blocked.with_extension("tmp").exists();
        for entry in fs::read_dir(&dir).unwrap().flatten(){if entry.file_type().unwrap().is_file(){fs::remove_file(entry.path()).unwrap();}}
        fs::remove_dir(blocked).unwrap();fs::remove_dir(dir).unwrap();
        assert!(saved.is_ok() && untouched,"保存不能覆盖或移走同名 .tmp 文件");
        assert!(!failed_tmp && leftovers==0,"失败的保存应清除本次临时文件");
    }

    #[test]
    fn atomic_write_replaces_existing_settings() {
        let dir=std::env::temp_dir().join(format!("daozai-save-{}-{}",std::process::id(),std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        fs::create_dir_all(&dir).unwrap();
        let path=dir.join("settings.txt");
        atomic_write(&path,b"focus_minutes=25\n").unwrap();
        atomic_write(&path,b"focus_minutes=26\n").unwrap();
        assert_eq!(fs::read(&path).unwrap(),b"focus_minutes=26\n");
        assert!(!path.with_extension("tmp").exists(),"保存后不应遗留临时配置");
        fs::remove_file(path).unwrap();
        fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn quality_concurrent_saves_publish_one_complete_value() {
        let dir=std::env::temp_dir().join(format!("daozai-quality-concurrent-{}",std::process::id()));fs::create_dir_all(&dir).unwrap();
        let path=dir.join("cache.lrc");let gate=std::sync::Arc::new(std::sync::Barrier::new(4));
        let workers:Vec<_>=(0..4u8).map(|byte|{let path=path.clone();let gate=gate.clone();std::thread::spawn(move||{gate.wait();atomic_write(&path,&vec![byte;128*1024])})}).collect();
        for worker in workers{worker.join().unwrap().unwrap();}
        let content=fs::read(&path).unwrap();assert_eq!(content.len(),128*1024);assert!(content.iter().all(|b|*b==content[0]));
        assert_eq!(fs::read_dir(&dir).unwrap().count(),1);fs::remove_file(path).unwrap();fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn weekly_todos_round_trip_and_reset_each_day() {
        // 2026-11-02 是周一。
        let mut weekly = TodoItem::new("周会 | 准备材料");
        weekly.repeat = 0b000_0101; // 周一、周三
        weekly.due = Some("2026-11-02 09:30".into());
        weekly.toggle("2026-11-02");
        weekly.reminded_on = Some("2026-11-02".into());
        let once = TodoItem { done_on: Some("2026-11-01".into()), reminded: true, due: Some("2026-11-01 08:00".into()), ..TodoItem::new("一次性") };
        let list = TodoList { items: vec![weekly.clone(), once.clone()] };
        let loaded = TodoList::parse(&list.serialize());
        assert_eq!(loaded.items.len(), 2);
        let w = &loaded.items[0];
        assert_eq!((w.text.as_str(), w.repeat, w.done_on.as_deref(), w.reminded_on.as_deref()), ("周会 | 准备材料", 0b101, Some("2026-11-02"), Some("2026-11-02")));
        assert!(w.done_for("2026-11-02") && !w.done_for("2026-11-04"), "重复待办第二天自动变回未完成");
        assert!(w.scheduled_on("2026-11-04") && !w.scheduled_on("2026-11-03"));
        assert!(!w.reminder_due("2026-11-02 10:00"), "当天已提醒");
        assert!(!w.reminder_due("2026-11-04 09:00") && w.reminder_due("2026-11-04 09:30"));
        assert!(!w.reminder_due("2026-11-03 10:00"), "不在选中的星期几不提醒");
        let o = &loaded.items[1];
        assert_eq!((o.repeat, o.reminded, o.done_on.as_deref()), (0, true, Some("2026-11-01")));
        assert!(o.done_for("2026-11-09") && o.scheduled_on("2026-11-03"));
        assert_eq!(loaded.progress("2026-11-03"), (1, 1));
        assert_eq!(loaded.progress("2026-11-04"), (1, 2));
        assert_eq!(loaded.display_order("2026-11-03"), vec![0, 1],"已完成事项应排在其他日期的未完成事项后面");
        assert_eq!(repeat_label(REPEAT_WORKDAYS), "工作日");
        assert_eq!(repeat_label(0b101_0101), "每周一、三、五、日");
        assert_eq!(repeat_tag(0b001_0101), "周一三五");
    }

    #[test]
    fn human_size_formats_units() {
        assert_eq!(human_size(0), "0 B");
        assert_eq!(human_size(512), "512 B");
        assert_eq!(human_size(1024), "1.0 KB");
        assert_eq!(human_size(1536 * 1024), "1.5 MB");
        assert_eq!(human_size(2 * 1024 * 1024 * 1024), "2.0 GB");
    }

    #[test]
    fn water_percent_clamps_at_100() {
        let w = Water { drunk_ml: 1000, ..Water::default() };
        assert!((w.percent() - 50.0).abs() < 0.01);
        let w = Water { drunk_ml: 5000, ..w };
        assert!((w.percent() - 100.0).abs() < 0.01);
    }
}

/// 仅保存应用标识与开关，不保存通知内容。
#[derive(Clone,Debug,Default)]
pub struct NotificationApps {pub items:Vec<(String,String,bool)>}
impl NotificationApps {
    pub fn load()->Self {
        let path=config_dir().join("notification-apps.json");
        let Ok(raw)=fs::read(path) else{return Self::default()};
        let Ok(json)=serde_json::from_slice::<serde_json::Value>(&raw) else{return Self::default()};
        let items=json.as_array().into_iter().flatten().filter_map(|a|Some((a.get("id")?.as_str()?.to_owned(),a.get("name")?.as_str()?.to_owned(),a.get("enabled")?.as_bool()?))).collect();Self{items}
    }
    pub fn save(&self){
        let list:Vec<_>=self.items.iter().map(|(id,name,enabled)|serde_json::json!({"id":id,"name":name,"enabled":enabled})).collect();
        let path=config_dir().join("notification-apps.json");if let Some(parent)=path.parent(){let _=fs::create_dir_all(parent);}if let Ok(data)=serde_json::to_vec(&list){let _=atomic_write(&path,&data);}
    }
    pub fn observe(&mut self,id:&str,name:&str)->bool{
        if let Some(item)=self.items.iter().find(|a|a.0==id){return item.2;}
        let enabled=true;
        self.items.push((id.to_string(),name.to_string(),enabled));self.save();enabled
    }
}
