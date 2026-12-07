//! MAA（明日方舟助手）对接状态。
//!
//! 日志跟随器、任务进度、常驻胶囊与偏好设置原来散落在 `App` 的字段区，
//! 这里把它们收成一个 SubState；行为方法暂留在 `App` / `extras`。

use crate::island_status::Status;
use crate::maa::{ProgressTracker, Watcher};
use crate::model;

pub(crate) struct MaaState {
    /// 事件日志跟随器（asst.log）。
    pub(crate) watch: Watcher,
    /// 进度日志跟随器（gui.log）。
    pub(crate) prog: Watcher,
    /// 任务进度追踪。
    pub(crate) tracker: ProgressTracker,
    /// 常驻胶囊状态。
    pub(crate) status: Option<Status>,
    /// 全部完成的提示截止时刻（Unix 秒）；0 = 未进入完成态。
    pub(crate) done_until: f64,
    /// 图标 PNG 路径缓存（首次从 exe 提取后记住）。
    pub(crate) icon: Option<String>,
    /// 偏好设置。
    pub(crate) prefs: model::MaaPrefs,
}

impl Default for MaaState {
    fn default() -> Self {
        Self {
            watch: Watcher::default(),
            prog: Watcher::default(),
            tracker: ProgressTracker::default(),
            status: None,
            done_until: 0.0,
            icon: None,
            prefs: model::MaaPrefs::load(),
        }
    }
}

use crate::extras::{unix_secs_f64, Alert, AlertSource};

impl crate::app::App {
    /// MAA 是否可对接：通知名单里勾选了 MAA，或用户手动指定了 MAA 程序。
    ///
    /// 后面这条很关键：MAA 只有在发过系统通知后才会被自动登记进名单，
    /// 换台机器 / 关掉 MAA 通知的用户名单里根本没有它，此时手选路径就是唯一入口。
    pub(crate) fn maa_enabled(&self) -> bool {
        if !self.maa.prefs.exe_path.trim().is_empty() {
            return true;
        }
        self.notification_apps.items.iter().any(|(id, name, on)| {
            *on && (name == "MAA" || id.to_ascii_lowercase().ends_with("maa.exe"))
        })
    }

    /// MAA 日志文件：优先用设置里的目录，其次从通知名单里 MAA 的 exe 路径推导 `<MAA目录>\debug`。
    pub(crate) fn maa_log_path(&self) -> Option<std::path::PathBuf> {
        let custom = self.maa.prefs.log_dir.trim();
        if !custom.is_empty() {
            return Some(std::path::PathBuf::from(custom).join("asst.log"));
        }
        let exe = self.maa_exe()?;
        crate::maa::log_dir_from_exe(&exe).map(|dir| dir.join("asst.log"))
    }

    /// 设置页选好 MAA 程序后写入偏好（换程序时顺便清掉图标缓存）。
    pub fn set_maa_exe(&mut self, path: String) {
        self.maa.prefs.exe_path = path;
        self.maa.prefs.save();
        self.maa.icon = None;
    }

    /// 设置页选好日志目录后写入偏好。
    pub fn set_maa_log_dir(&mut self, path: String) {
        self.maa.prefs.log_dir = path;
        self.maa.prefs.save();
    }

    /// MAA 可执行文件路径：优先用设置里手选的，其次取通知名单里登记的那份。
    pub(crate) fn maa_exe(&self) -> Option<String> {
        let custom = self.maa.prefs.exe_path.trim();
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
        if !self.maa.prefs.resident_progress {
            self.maa.status = None;
            return;
        }
        let now = unix_secs_f64();
        let Some(p) = self.maa.tracker.snapshot() else {
            self.maa.status = None;
            return;
        };
        // 图标：首次从 MAA.exe 提取成 PNG 缓存，之后直接读图片。
        let icon = match &self.maa.icon {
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
                self.maa.icon = Some(path.clone());
                path
            }
        };
        if p.running {
            self.maa.done_until = 0.0;
            // 运行中：15 秒持续续期；MAA 停下后不再续期，自动撤下（不会留僵尸胶囊）。
            let text = if p.current.is_empty() {
                "运行中".to_string()
            } else {
                p.current.clone()
            };
            let detail = if p.total > 0 {
                format!("{}/{} 个任务", p.done, p.total)
            } else {
                String::new()
            };
            self.maa.status = Some(crate::island_status::Status {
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
                app: "maa".into(),
                badge: None,
                banner_only: false,
                paused: false,
            });
            return;
        }
        // 跑完：绿色「任务完成」停留几秒后撤下。
        let all_done = p.total > 0 && p.done >= p.total;
        if all_done {
            if self.maa.done_until <= 0.0 {
                self.maa.done_until = now + 8.0;
            }
            if now < self.maa.done_until {
                self.maa.status = Some(crate::island_status::Status {
                    id: "maa".into(),
                    text: "任务完成".into(),
                    detail: format!("{} 个任务", p.total),
                    seconds: 8.0,
                    progress: Some(1.0),
                    color: "green".into(),
                    click: String::new(),
                    app: "maa".into(),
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
        self.maa.status = None;
    }

    /// 把一条 MAA 事件转成岛上提示（时长取 MAA 偏好）。
    ///
    /// 常驻进度胶囊开启时，任务开始/完成/全部完成都不再弹横幅——胶囊本身就在
    /// 显示当前任务和进度，再弹一条会重复。公招高星、出错仍单独提示（胶囊表达不了）。
    pub(crate) fn maa_event(&mut self, event: crate::maa::Event) {
        let resident = self.maa.prefs.resident_progress;
        let (title, body) = match event {
            crate::maa::Event::ChainStart(_, label) => {
                if !self.maa.prefs.notify_chain || resident {
                    return;
                }
                ("MAA".to_string(), format!("开始{label}"))
            }
            crate::maa::Event::ChainDone(_, label) => {
                if !self.maa.prefs.notify_chain || resident {
                    return;
                }
                ("MAA".to_string(), format!("{label}完成"))
            }
            crate::maa::Event::AllDone(_) => {
                if !self.maa.prefs.notify_chain || resident {
                    return;
                }
                ("MAA".to_string(), "日常任务全部完成".to_string())
            }
            crate::maa::Event::RecruitStar(level) => {
                if !self.maa.prefs.notify_recruit_star {
                    return;
                }
                ("MAA 公招".to_string(), format!("刷出 {level} 星 tag"))
            }
            crate::maa::Event::Error(label) => {
                if !self.maa.prefs.notify_error {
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
            duration: self.maa.prefs.seconds as f64,
            bluetooth: None,
            meeting: None,
            status: None,
            unread: None,
        };
        self.enqueue_alert(a, false);
    }
}
