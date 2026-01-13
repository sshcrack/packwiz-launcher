// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod consts;
mod deletion_guard;
mod modpack;
mod platform;
mod util;

use deletion_guard::TemporaryFileCleaner;
use download_extract_progress::{download_github, extract_zip};
use futures_util::{StreamExt, pin_mut};
use modpack::install_modpack;
use std::path::PathBuf;
use tauri::{AppHandle, Emitter, Manager};
use tokio::process::Command;
use util::{ModpackConfig, ModpackList};

// Learn more about Tauri commands at https://tauri.app/develop/calling-rust/

/// Fetches the list of available modpacks from the server
#[tauri::command]
async fn fetch_modpack_list(server_url: String) -> Result<ModpackList, String> {
    println!("Fetching modpack list from {}", server_url);
    util::fetch_modpack_list(&server_url).await
}

/// Fetches a specific modpack config from the server
#[tauri::command]
async fn fetch_modpack_config(
    server_url: String,
    modpack_id: String,
) -> Result<ModpackConfig, String> {
    util::fetch_modpack_config(&server_url, &modpack_id).await
}

#[tauri::command]
fn get_prism_launcher_exec(app: AppHandle) -> Result<Option<PathBuf>, String> {
    platform::get_prism_launcher_exec(&app)
        .map_err(|e| format!("Failed to get PrismLauncher executable: {}", e))
}

#[tauri::command]
fn check_instance_exists(app: AppHandle, modpack_id: String) -> Result<bool, String> {
    let install_path = util::get_prism_launcher_dir(&app)
        .map_err(|e| format!("Failed to get installation directory: {}", e))?;
    let instance_dir = install_path.join("instances").join(modpack_id);
    Ok(instance_dir.exists())
}

#[tauri::command]
fn remove_instance(app: AppHandle, modpack_id: String) -> Result<(), String> {
    let install_path = util::get_prism_launcher_dir(&app)
        .map_err(|e| format!("Failed to get installation directory: {}", e))?;
    let instance_dir = install_path.join("instances").join(modpack_id);
    if instance_dir.exists() {
        std::fs::remove_dir_all(&instance_dir)
            .map_err(|e| format!("Failed to remove instance: {}", e))?;
    }
    Ok(())
}

#[tauri::command]
async fn launch_modpack(app: AppHandle, modpack_id: String) -> Result<(), String> {
    println!("Launching modpack with ID: {}", modpack_id);
    let install_path = util::get_prism_launcher_dir(&app)
        .map_err(|e| format!("Failed to get installation directory: {}", e))?;
    let prism_launcher_exe = install_path.join("prismlauncher.exe");
    if !prism_launcher_exe.exists() {
        return Err("PrismLauncher not installed".into());
    }

    let status = Command::new(&prism_launcher_exe)
        .arg("--launch")
        .arg(&modpack_id)
        .status()
        .await
        .map_err(|e| format!("Failed to launch PrismLauncher: {}", e))?;

    if !status.success() {
        return Err(format!(
            "PrismLauncher exited with code {:?}",
            status.code().unwrap_or(-1)
        ));
    }

    Ok(())
}

#[tauri::command]
async fn install_modpack_and_launcher(app: AppHandle, config: ModpackConfig) -> Result<(), String> {
    println!("Installing modpack and PrismLauncher for ID: {}", config.id);
    // Get the data directory
    let install_path = util::get_prism_launcher_dir(&app)
        .map_err(|e| format!("Failed to get installation directory: {}", e))?;
    let prism_launcher_exe = install_path.join("prismlauncher.exe");

    // Check if PrismLauncher is already installed
    let prism_exists = prism_launcher_exe.exists();

    if !prism_exists {
        // Create the directory if it doesn't exist
        std::fs::create_dir_all(&install_path)
            .map_err(|e| format!("Failed to create installation directory: {}", e))?;

        // Emit progress update
        app.emit(
            "install_progress",
            (0.0, "Starting portable installation..."),
        )
        .unwrap();

        // Installing PrismLauncher
        let tmp_file = TemporaryFileCleaner::new();
        let s = download_github(
            "PrismLauncher/PrismLauncher",
            |s| s.to_lowercase().contains("portable") && s.contains("MSVC") && !s.contains("arm64"),
            tmp_file.file_path(),
            None,
        )
        .await;

        if let Err(e) = s {
            return Err(format!("Failed to download PrismLauncher: {}", e));
        }

        let stream = s.unwrap();

        pin_mut!(stream);
        while let Some(res) = stream.next().await {
            let (percentage, msg) =
                res.map_err(|e| format!("Error downloading PrismLauncher: {}", e))?;

            app.emit("install_progress", (percentage / 3.0, msg))
                .unwrap();
        }

        app.emit("install_progress", (0.333, "Extracting PrismLauncher"))
            .unwrap();

        println!("Extracting PrismLauncher to: {}", install_path.display());

        // Extracting PrismLauncher
        let extract = extract_zip(tmp_file.file_path(), &install_path).await;
        pin_mut!(extract);

        while let Some(res) = extract.next().await {
            let (percentage, msg) =
                res.map_err(|e| format!("Error extracting PrismLauncher: {}", e))?;

            app.emit("install_progress", (0.333 + percentage / 3.0, msg))
                .unwrap();
        }
    } else {
        log::info!(
            "PrismLauncher already installed at: {}",
            prism_launcher_exe.display()
        );
        app.emit(
            "install_progress",
            (
                0.666,
                "PrismLauncher already installed, installing modpack...",
            ),
        )
        .unwrap();
    }
    let install = install_modpack(&install_path, &prism_launcher_exe, &config);
    pin_mut!(install);

    while let Some(res) = install.next().await {
        let (percentage, msg) = res.map_err(|e| format!("Error installing modpack: {}", e))?;
        app.emit("install_progress", (0.666 + percentage / 3.0, msg))
            .unwrap();
    }
    Ok(())
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_os::init())
        .plugin(
            tauri_plugin_log::Builder::new()
                .target(tauri_plugin_log::Target::new(
                    tauri_plugin_log::TargetKind::LogDir {
                        file_name: Some("logs".to_string()),
                    },
                ))
                .build(),
        )
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let w = app.webview_windows();
            let (_, w) = w.iter().next().ok_or("No webview window found")?;

            w.set_title("sshmods")?;
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            fetch_modpack_list,
            fetch_modpack_config,
            get_prism_launcher_exec,
            check_instance_exists,
            remove_instance,
            launch_modpack,
            install_modpack_and_launcher
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
