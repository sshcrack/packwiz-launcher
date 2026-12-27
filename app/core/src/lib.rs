//! Everything the installer does, without the window.

mod config;
mod ini;
mod install;
mod net;
mod pack;
mod prism;
#[cfg_attr(windows, path = "windows.rs")]
#[cfg_attr(target_os = "macos", path = "macos.rs")]
#[cfg_attr(not(any(windows, target_os = "macos")), path = "linux.rs")]
mod system;

pub use config::{Package, PackConfig};
pub use install::{Installed, install, locate};
pub use prism::{Location, remembered_folder};
pub use system::{PLACES, show};
