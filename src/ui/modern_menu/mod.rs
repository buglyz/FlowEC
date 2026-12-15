//! Modern Warm Paper & Terracotta layered cascading context menu.

pub mod model;
#[cfg(windows)]
pub mod popup;
#[cfg(windows)]
pub mod renderer;

pub use model::MenuItem;
#[cfg(windows)]
pub use popup::show_modern_popup_menu;
