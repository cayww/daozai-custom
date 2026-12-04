//! 会议勿扰与通知规则状态。
//!
//! 这些字段原来散落在 `App` 的「通知/状态总线」区，实际只在会议扫描与
//! 通知匹配两条路径上使用，适合作为第一块 SubState 拆出。

use crate::model;

pub(crate) struct MeetingState {
    /// 勿扰截止时刻（app 时间）；> t 期间不弹提示、不闪铃铛，验证码除外。
    pub(crate) quiet_until: f64,
    /// 已经自动勿扰过的会议（uid|start），避免同一场会重复触发。
    pub(crate) quiet_meeting_key: Option<String>,
    /// 上次检查会议勿扰的时刻（每 5 秒查一次，别每帧都拼日程）。
    pub(crate) meeting_checked_at: f64,
    /// 会议提醒扫描的签名缓存：(触发时刻 now_ts, 数据源内容 hash)。
    pub(crate) meeting_scan_sig: Option<(i64, u64)>,
    /// 今日会议候选缓存：(日期, 生成时刻, (开始, 结束, uid))。
    pub(crate) meeting_plan: (String, f64, Vec<(i64, i64, String)>),
    /// 通知规则（notice-rules.json）：静音 / 高亮 / 自动复制。
    pub(crate) notice_rules: model::NoticeRules,
}

impl Default for MeetingState {
    fn default() -> Self {
        Self {
            quiet_until: 0.0,
            quiet_meeting_key: None,
            meeting_checked_at: 0.0,
            meeting_scan_sig: None,
            meeting_plan: (String::new(), f64::MIN, Vec::new()),
            notice_rules: model::NoticeRules::load(),
        }
    }
}
