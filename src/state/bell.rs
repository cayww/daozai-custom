//! 通知铃铛与「稍后提醒」队列。
//!
//! 这三个字段只在通知触发与到期检查两条路径上使用，先从 `App` 收成一个 SubState。

pub(crate) struct BellState {
    /// 铃铛亮到什么时候（app 时间）；0 = 不亮。
    pub(crate) until: f64,
    /// 最近一次点亮铃铛的时刻，供常驻栏取 max。
    pub(crate) at: f64,
    /// 「稍后提醒」队列：(到期时刻, 标题, 正文)。
    pub(crate) snoozed: Vec<(f64, String, String)>,
}

impl Default for BellState {
    fn default() -> Self {
        Self { until: 0.0, at: -10.0, snoozed: Vec::new() }
    }
}
