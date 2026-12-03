//! 页面域：元数据注册表 + 页面视图描述。
//!
//! 目录化是解耦的第一步：页面相关纯数据/表不再散落在 `app.rs` / `extras.rs`。
//! 具体页面实现后续再按 `page/<name>.rs` 迁入。

pub mod registry;
pub mod view;
