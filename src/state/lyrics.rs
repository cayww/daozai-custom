//! 歌词状态：查询任务、重试计数、缓存与接收端。
//!
//! 这些类型原来定义在 `app.rs`，只被歌词轮询路径使用；
//! `app.rs` 用 `pub(crate) use` 保留 `crate::app::*` 路径。
use crate::lyrics;
use crate::smtc::NowPlaying;

/// 发起歌词查询时的歌曲信息，用来判断之后的变化是换歌还是信息补全。
#[derive(Clone, Debug, Default)]
pub(crate) struct LyricSong {
    pub source: String,
    pub title: String,
    pub artist: String,
    pub duration: f64,
    pub song_id: Option<u64>,
}

impl LyricSong {
    pub(crate) fn of(media: &NowPlaying) -> Self {
        Self {
            source: media.source.clone(),
            title: media.title.clone(),
            artist: media.artist.clone(),
            duration: media.duration,
            song_id: media.song_id,
        }
    }
}

/// 等待旧请求结束后再发起的在线查询（同一时间只保留一个网络线程）。
pub(crate) struct LyricsJob {
    pub(crate) source: String,
    pub(crate) title: String,
    pub(crate) artist: String,
    pub(crate) duration: f64,
    pub(crate) song_id: Option<u64>,
    pub(crate) cached: Option<lyrics::Lyrics>,
    pub(crate) native_only: bool,
    pub(crate) manual: bool,
}

#[derive(Default)]
pub(crate) struct LyricsState {
    pub key: String,
    /// 本次查询对应的歌曲；为空表示还没有按歌曲发起过查询。
    pub song: Option<LyricSong>,
    /// 旧请求未结束时排队的在线查询；本机歌词轮询不等它，换歌后立即开始。
    pub pending: Option<LyricsJob>,
    pub island_animation_started: bool,
    pub scroll_animation_started: bool,
    pub loading: bool,
    pub error: Option<lyrics::FetchError>,
    pub retry_at: Option<f64>,
    /// 发起本次查询时已知的歌曲 ID；之后才拿到 ID 且还没有同步歌词时，按 ID 再查一次。
    pub song_id: Option<u64>,
    /// 同一首歌已自动重试的次数；达到上限后停止，避免整首歌期间反复读盘或联网。
    pub attempts: u32,
    /// 用户点了「重试」：下一次查询跳过近期「没有歌词」的记录。
    pub manual_retry: bool,
    pub lyrics: Option<lyrics::Lyrics>,
    pub rx: Option<std::sync::mpsc::Receiver<Result<(lyrics::Lyrics, bool), lyrics::FetchError>>>,
    pub native_rx: Option<std::sync::mpsc::Receiver<Option<lyrics::Lyrics>>>,
}
