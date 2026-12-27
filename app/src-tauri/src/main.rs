// No console window beside the installer
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use installer_core::{Installed, PackConfig, SUPPORTED, install, locate, play, remembered_folder};
use serde::Serialize;
use tauri::ipc::Channel;
use tauri::{AppHandle, Manager, State};

struct Installer {
    config: Result<PackConfig, String>,
    installed: Mutex<Option<Installed>>,
}

#[derive(Serialize)]
struct Start<'a> {
    config: Option<&'a PackConfig>,
    /// Why nothing can be installed
    problem: Option<&'a str>,
    folder: Option<PathBuf>,
    has_prism: bool,
}

#[derive(Serialize)]
struct Failure {
    message: String,
    detail: String,
    log: PathBuf,
}

fn log_file(app: &AppHandle) -> PathBuf {
    app.path().app_log_dir().unwrap_or_default().join("installer.log")
}

fn app_data(app: &AppHandle) -> PathBuf {
    app.path().app_local_data_dir().unwrap_or_default()
}

#[tauri::command]
fn start<'a>(app: AppHandle, installer: State<'a, Installer>) -> Start<'a> {
    let config = installer.inner().config.as_ref();
    let problem = if SUPPORTED { config.err().map(String::as_str) } else { Some("This installer only works on Windows. Elsewhere, install Prism Launcher and import the pack there.") };
    let folder = config.ok().and_then(|config| remembered_folder(&app_data(&app), &config.id()));
    Start { config: config.ok(), problem, has_prism: locate(folder.as_deref()).is_some(), folder }
}

#[tauri::command]
fn has_prism(folder: Option<PathBuf>) -> bool {
    locate(folder.as_deref()).is_some()
}

#[tauri::command]
async fn run(app: AppHandle, folder: Option<PathBuf>, progress: Channel<(f32, String)>) -> Result<(), Failure> {
    let handle = app.clone();
    let done = tauri::async_runtime::spawn_blocking(move || {
        let config = handle.state::<Installer>().config.clone().map_err(|e| (e, String::new()))?;
        let mut last = (-1.0, String::new());
        install(&config, folder.as_deref(), &app_data(&handle), &mut |part, text| {
            if part - last.0 >= 0.005 || text != last.1 {
                last = (part, text.into());
                let _ = progress.send(last.clone());
            }
        })
        .map_err(|e| {
            log::error!("{e:?}");
            (e.to_string(), e.chain().skip(1).map(|cause| cause.to_string().trim_end_matches('.').to_owned()).collect::<Vec<_>>().join(": "))
        })
    })
    .await
    .unwrap_or_else(|e| {
        log::error!("{e}");
        Err(("Something went wrong inside the installer. Try again.".into(), e.to_string()))
    });
    match done {
        Ok(installed) => {
            *app.state::<Installer>().installed.lock().unwrap() = Some(installed);
            Ok(())
        }
        Err((message, detail)) => Err(Failure { message, detail, log: log_file(&app) }),
    }
}

/// Starts the pack and ends the installer.
#[tauri::command]
fn play_pack(app: AppHandle, installer: State<Installer>) -> Result<(), String> {
    if let Some(installed) = installer.installed.lock().unwrap().as_ref() {
        play(installed).map_err(|e| {
            log::error!("{e:?}");
            e.to_string()
        })?;
    }
    app.exit(0);
    Ok(())
}

#[tauri::command]
fn show_log(app: AppHandle) {
    let _ = std::process::Command::new("explorer").arg(log_file(&app).parent().unwrap_or(Path::new("."))).spawn();
}

fn read_config() -> Result<PackConfig, String> {
    // `tauri dev` has nothing appended: PACK_CONFIG=pack.json pnpm tauri dev
    #[cfg(debug_assertions)]
    if let Some(path) = std::env::var_os("PACK_CONFIG") {
        return PackConfig::parse(&std::fs::read(path).map_err(|e| e.to_string())?).map_err(|e| format!("{e:#}"));
    }
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    PackConfig::read_from(&exe).map_err(|e| e.to_string())
}

fn main() {
    tauri::Builder::default()
        .plugin(
            tauri_plugin_log::Builder::new()
                .level(log::LevelFilter::Info)
                .clear_targets()
                .target(tauri_plugin_log::Target::new(tauri_plugin_log::TargetKind::LogDir { file_name: Some("installer".into()) }))
                .build(),
        )
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let config = read_config();
            log::info!("{} {}: {config:?}", env!("CARGO_PKG_NAME"), env!("CARGO_PKG_VERSION"));
            if let (Ok(config), Some(window)) = (&config, app.get_webview_window("main")) {
                window.set_title(&format!("{} Installer", config.name))?;
                window.set_theme(Some(if config.theme == "light" { tauri::Theme::Light } else { tauri::Theme::Dark }))?;
            }
            app.manage(Installer { config, installed: Mutex::default() });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![start, has_prism, run, play_pack, show_log])
        .run(tauri::generate_context!())
        .expect("the window could not be opened");
}
