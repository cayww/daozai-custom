//! 配置模型与设置结构；定义按域拆到子模块，这里统一再导出保持旧路径。
mod appearance;
mod config;
mod pages;
mod settings;
mod todo;
mod wechat;
pub use appearance::*;
pub use config::*;
pub use pages::*;
pub use settings::*;
pub use todo::*;
pub use wechat::*;
// 持久化与状态模型。
//
// 文件布局与原工具同名同结构（原工具字符串中可见的路径与键名），但默认目录
// 用独立的 `%APPDATA%\DaozaiCustom`，避免与原工具的 `%APPDATA%\Nusa` 互相覆盖：
//   %APPDATA%\DaozaiCustom\settings.txt   -> pet=0/1, minimal=0/1
//   %APPDATA%\DaozaiCustom\todo.txt
//   %APPDATA%\DaozaiCustom\water.txt      -> bottle=<ml> / goal=<ml> / start=YYYY-MM-DD
//   %APPDATA%\DaozaiCustom\shelf.txt      -> 置物清单（每行一个绝对路径）
//
// 设置环境变量 `DAOZAI_DATA_DIR` 可把以上目录整体改到别处（用于与已安装的
// 原工具并存、或跑测试时不碰真实数据）。

use std::fs;
use std::path::{Path, PathBuf};
use crate::locale::Language;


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
        0 => crate::t!("model.does_not_repeat").into(),
        REPEAT_ALL => crate::t!("model.daily").into(),
        REPEAT_WORKDAYS => crate::t!("model.weekdays").into(),
        REPEAT_WEEKEND => crate::t!("model.weekends").into(),
        mask => {
            let days: Vec<&str> = (0..7).filter(|i| mask & (1 << i) != 0).map(|i| weekday_names()[i]).collect();
            crate::t!("model.every", arg0 = days.join(crate::t!("model.list_separator")))
        }
    }
}

/// 列表里的短标签：「每天」「工作日」「周末」「周一三五」。
pub fn repeat_tag(mask: u8) -> String {
    match mask & REPEAT_ALL {
        0 => String::new(),
        REPEAT_ALL => crate::t!("model.daily").into(),
        REPEAT_WORKDAYS => crate::t!("model.weekdays").into(),
        REPEAT_WEEKEND => crate::t!("model.weekends").into(),
        mask => {
            let days: Vec<&str> = (0..7).filter(|i| mask & (1 << i) != 0).map(|i| weekday_names()[i]).collect();
            crate::t!("model.text", arg0 = days.join(crate::t!("model.path_separator")))
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct TodoList {
    pub items: Vec<TodoItem>,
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

#[derive(Clone, Debug, Default)]
pub struct Shelf {
    pub items: Vec<PathBuf>,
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

/// 名单默认为空：没有内置种子，`phone-apps.json` 不存在时也不再自动写盘 ——
/// 想加条目直接编辑 JSON（或设置页「添加 App」）。名单未命中时由
/// `system::phone_app` 按来电/短信特征与短名兜底判定。
#[derive(Default)]
pub struct PhoneApps {
    pub items:Vec<(String,String,bool)>,
    #[cfg(not(test))]
    modified:Option<std::time::SystemTime>,
}
#[derive(serde::Serialize, serde::Deserialize, Clone, PartialEq, Debug)]
pub struct BridgePrefs {
    /// 下载完成后绿色胶囊的显示秒数（3..=60）。
    pub done_seconds: u32,
    /// 小于该大小（MB）的下载不显示进度胶囊、只在完成时提示；0 = 全部显示进度。
    pub min_progress_mb: u32,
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

        // 新用户与没显式写过该键的老配置都默认开启温度监测。
        assert!(Settings::default().performance_temperature);
        assert!(disabled_by_default.performance_temperature);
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
    fn island_size_default_follows_screen_scale_and_caps_at_200() {
        assert_eq!(ISLAND_SIZE_MAX, 200, "岛体大小最大 200%");
        assert_eq!(island_size_value(200), 200);
        assert_eq!(default_island_size(1.0), 100);
        assert_eq!(default_island_size(1.25), 125, "125% 屏默认 125%");
        assert_eq!(default_island_size(1.5), 150);
        assert_eq!(default_island_size(1.75), 175);
        assert_eq!(default_island_size(2.0), 200);
        assert_eq!(default_island_size(2.5), 200, "高于 200% 的屏幕也封顶 200%");
    }

    #[test]
    fn settings_load_resolves_island_size_absolute_and_migrates_legacy_values() {
        let _guard = crate::ui_tests::ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!("daozai-island-size-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.txt");
        let previous = std::env::var_os("DAOZAI_DATA_DIR");
        std::env::set_var("DAOZAI_DATA_DIR", &dir);
        let old_scale = screen_scale();
        set_screen_scale(1.25);

        // 首次启动（无配置文件）：默认 = 屏幕缩放百分比。
        let _ = fs::remove_file(&path);
        assert_eq!(Settings::load().island_size, 125, "125% 屏默认应为 125%");
        // 旧配置（相对系统 DPI、无绝对标记）：140% 折算成 140×1.25=175%，保持升级前后观感。
        fs::write(&path, "island_size=140\n").unwrap();
        let legacy = Settings::load();
        assert_eq!(legacy.island_size, 175);
        // 保存后写入绝对语义标记，读回不重复折算；超过上限封顶 200。
        legacy.save();
        assert_eq!(Settings::load().island_size, 175);
        fs::write(&path, "island_size=200\nisland_size_abs=1\n").unwrap();
        assert_eq!(Settings::load().island_size, 200);
        fs::write(&path, "island_size=999\nisland_size_abs=1\n").unwrap();
        assert_eq!(Settings::load().island_size, 200);

        set_screen_scale(old_scale);
        match previous {
            Some(previous) => std::env::set_var("DAOZAI_DATA_DIR", previous),
            None => std::env::remove_var("DAOZAI_DATA_DIR"),
        }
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
    fn todo_preserves_literal_reminder_prefix(){
        use super::TodoList;
        for text in ["@due: 复查合同", "@due:2026-12-08 09:00|0|整理"] {
            let list=TodoList{items:vec![TodoItem::new(text)]};
            let restored=TodoList::parse(&list.serialize());
            assert_eq!(restored.items[0].text,text,"字面 @due: 前缀不应被当成提醒字段丢掉");
        }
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
