//! Vrstva nad macOS: displeje, pozadí a systémové události. Jediné místo s `unsafe`.
//! Na jiných OS je crate prázdná.

#[cfg(target_os = "macos")]
mod about;
#[cfg(target_os = "macos")]
mod activate;
#[cfg(target_os = "macos")]
mod displays;
#[cfg(target_os = "macos")]
mod error;
#[cfg(target_os = "macos")]
mod events;
#[cfg(target_os = "macos")]
mod login;
#[cfg(target_os = "macos")]
mod paths;
#[cfg(target_os = "macos")]
mod wallpaper;

#[cfg(target_os = "macos")]
pub use about::show_about_panel;
#[cfg(target_os = "macos")]
pub use activate::activate_app;
#[cfg(target_os = "macos")]
pub use displays::displays;
#[cfg(target_os = "macos")]
pub use error::MacError;
#[cfg(target_os = "macos")]
pub use events::{SystemEvent, Watcher, run_main_loop, watch};
#[cfg(target_os = "macos")]
pub use login::{
    LoginItem, LoginUnavailable, login_availability, login_item_status, open_login_items_settings,
    set_login_item,
};
#[cfg(target_os = "macos")]
pub use objc2::MainThreadMarker;
#[cfg(target_os = "macos")]
pub use paths::app_support_dir;
#[cfg(target_os = "macos")]
pub use wallpaper::{current_wallpaper, set_wallpaper};
