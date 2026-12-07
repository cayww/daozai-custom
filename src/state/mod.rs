//! 从 `App` 逐步拆出的领域子状态。
//!
//! 每个子状态只收拢一组高内聚字段；`App` 保留字段访问点，后续再把行为搬进来。

pub(crate) mod app_icon;
pub(crate) mod bell;
pub(crate) mod maa;
pub(crate) mod lyrics;
pub(crate) mod media;
pub(crate) mod meeting;

pub(crate) use bell::BellState;
pub(crate) use maa::MaaState;
pub(crate) use media::MediaState;
pub(crate) use meeting::MeetingState;

// 第二轮分组并入的模块；原 crate 路径由 lib.rs re-export 保留。
pub mod island_status;
pub mod otp;
