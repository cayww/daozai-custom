//! 输入状态原语：滚轮累积器等与具体页面无关的输入处理状态。

/// 高精度滚轮累积器：小幅输入按 0.18 秒窗口合并，达到 8 点阈值后翻一段。
#[derive(Clone, Copy, Debug)]
pub(crate) struct WheelAccumulator {
    pub(crate) delta: f32,
    pub(crate) last_at: f64,
}

impl Default for WheelAccumulator {
    fn default() -> Self {
        Self { delta: 0.0, last_at: -1.0 }
    }
}

impl WheelAccumulator {
    /// 清空未达到阈值的余量，不重置时间窗（与旧 `wheel_delta = 0.0` 等价）。
    pub(crate) fn reset(&mut self) {
        self.delta = 0.0;
    }

    /// 吞入一次滚轮增量；达到阈值时返回 `Some(向下一页)` 并清空余量。
    pub(crate) fn push(&mut self, now: f64, scroll: f32) -> Option<bool> {
        if now - self.last_at > 0.18 || self.delta * scroll < 0.0 {
            self.delta = 0.0;
        }
        self.last_at = now;
        self.delta += scroll;
        if self.delta.abs() >= 8.0 {
            let next = self.delta < 0.0;
            self.delta = 0.0;
            Some(next)
        } else {
            None
        }
    }
}
