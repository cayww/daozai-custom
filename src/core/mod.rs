//! 核心类型：每帧输入/输出协议与 GPU 控件槽位。
//!
//! 目标是把 `App` 收敛为编排器；这一步先把不依赖 `App` 的槽位枚举归位。

pub(crate) mod ctl;
pub(crate) mod ctl_layout;
pub(crate) mod input;
pub mod frame;
pub mod protocol;

// 第二轮分组并入的模块；原 crate 路径由 lib.rs re-export 保留。
pub mod app;
pub mod model;
pub mod maa;
pub mod locale;
pub(crate) mod extras;
