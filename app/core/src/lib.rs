//! Everything the installer does, without the window.

mod config;
mod ini;
mod install;
mod net;
mod pack;
mod prism;
mod system;

pub use config::PackConfig;
pub use install::{Installed, install, play};
pub use prism::{Location, locate, remembered_folder};
pub use system::SUPPORTED;
