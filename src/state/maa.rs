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
