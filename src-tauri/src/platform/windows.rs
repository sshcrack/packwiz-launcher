use directories::{BaseDirs, UserDirs};
use mslnk::ShellLink;
use std::path::{Path, PathBuf};
use tauri::AppHandle;

use crate::util::get_roaming_profile_dir;

pub async fn create_shortcut(
    prism_exec: &Path,
    instance_name: &str,
    config_name: &str,
    shortcut_icon: &Path,
) -> Result<(), anyhow::Error> {
    let mut lnk = ShellLink::new(prism_exec)?;
    lnk.set_arguments(Some(format!("-l \"{}\"", instance_name)));
    lnk.set_icon_location(Some(shortcut_icon.to_string_lossy().to_string()));

    if let Some(user_dirs) = UserDirs::new() {
        if let Some(desktop_dir) = user_dirs.desktop_dir() {
            lnk.create_lnk(desktop_dir.join(format!("{}.lnk", config_name)))?;
            log::info!("Created shortcut on desktop: {:?}", desktop_dir);
        } else {
            log::warn!("No desktop directory found, skipping link creation");
        }
    }

    if let Some(base_dirs) = BaseDirs::new() {
        let app_data = base_dirs
            .data_dir()
            .join("Microsoft/Windows/Start Menu/Programs/sshmods");
        if !app_data.exists() {
            std::fs::create_dir_all(&app_data)?;
        }

        lnk.create_lnk(app_data.join(format!("{}.lnk", config_name)))?;
        log::info!("Created shortcut in app data: {:?}", app_data);
    }

    Ok(())
}

pub fn get_prism_launcher_exec(app: &AppHandle) -> tauri::Result<Option<PathBuf>> {
    let res = get_prism_launcher_data(app)?
        .map(|d| {
            let exe_path = d.join("prismlauncher.exe");
            if exe_path.exists() {
                Some(exe_path)
            } else {
                None
            }
        })
        .flatten();

    Ok(res)
}

pub fn get_prism_launcher_data(app: &AppHandle) -> tauri::Result<Option<PathBuf>> {
    Ok(get_roaming_profile_dir(app)?.join("prismlauncher").into())
}
