//! render 领域模块分组；原 crate 路径由 lib.rs re-export 保留。
pub mod anim;
pub mod oled_shift;
pub mod glass;
pub mod skin_paint;
pub mod skin_spec;
pub mod icons;
#[cfg(windows)]
pub mod backdrop;
#[cfg(windows)]
pub mod composition;
#[cfg(windows)]
pub mod layered;
pub mod shape;
pub mod material_pass;
pub(crate) mod fluid;
pub(crate) mod themed_skins;
