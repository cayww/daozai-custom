//! features 领域模块分组；原 crate 路径由 lib.rs re-export 保留。
pub mod diagnostics_tool;
pub mod messenger;
pub mod bt;
pub mod quota;
pub mod shelf_smart;
pub(crate) mod pet;
pub(crate) mod pet_expressions;
pub mod performance;
#[cfg(windows)]
pub mod system;
