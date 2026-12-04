//! 当前播放媒体状态。
//!
//! `NowPlaying` 由 SMTC / 本地播放器写入，渲染与歌词路径只读；
//! `gap_until` 是切歌后短暂屏蔽视频页回退的时间戳。

use crate::smtc::NowPlaying;

pub(crate) struct MediaState {
    /// 当前播放媒体（标题、作者、进度、播放状态等）。
    pub(crate) now: NowPlaying,
    /// 切歌后短暂屏蔽视频页回退，直到这个 app 时刻。
    pub(crate) gap_until: f64,
}

impl Default for MediaState {
    fn default() -> Self {
        Self { now: NowPlaying::default(), gap_until: 0.0 }
    }
}
