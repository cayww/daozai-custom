//! 音乐与歌词能力：播放状态、歌词样式、系统媒体会话与媒体插件。

pub mod lyrics;
pub(crate) mod lyrics_style;
pub mod smtc;
pub mod music_volume;
#[cfg(windows)]
pub mod media_plugin;
