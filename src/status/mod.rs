//! 状态域：常驻状态条目的合并与快照。
//!
//! 生产逻辑（状态从哪来）仍在 `App`，这里只消费不可变输入，生成渲染只读的快照。

mod snapshot;

pub(crate) use snapshot::Snapshot;

#[cfg(test)]
pub(crate) use snapshot::merge;
