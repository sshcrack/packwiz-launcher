// No console window beside the installer
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Duration;

use installer_core::{Installed, PLACES, PackConfig, Package, install, locate, remembered_folder, show};
use serde::Serialize;
use tauri::window::Color;
use tauri::ipc::{Channel, Response};
use tauri::{AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, State, WebviewWindow, WindowEvent};

struct Installer {
    package: Result<Package, String>,
    installed: Mutex<Option<Installed>>,
}

#[derive(Serialize)]
struct Start<'a> {
    config: Option<&'a PackConfig>,
    /// Why nothing can be installed
    problem: Option<&'a str>,
    folder: Option<PathBuf>,
    has_prism: bool,
    places: &'static str,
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
    let package = installer.inner().package.as_ref();
    let config = package.ok().map(|package| &package.config);
    let folder = config.and_then(|config| remembered_folder(&app_data(&app), &config.id()));
    let has_prism = config.is_some_and(|config| locate(config, folder.as_deref()).is_some());
    Start { config, problem: package.err().map(String::as_str), has_prism, folder, places: PLACES }
}

#[tauri::command]
fn has_prism(installer: State<Installer>, folder: Option<PathBuf>) -> bool {
    installer.package.as_ref().is_ok_and(|package| locate(&package.config, folder.as_deref()).is_some())
}

/// A picture, video or font of the pack
#[tauri::command]
async fn art(app: AppHandle, name: String) -> Result<Response, String> {
    let load = move || app.state::<Installer>().package.as_ref().map_err(Clone::clone)?.art(&name).map_err(|e| format!("{e:#}"));
    let loaded = tauri::async_runtime::spawn_blocking(load).await.map_err(|e| e.to_string())?;
    loaded.map(Response::new).inspect_err(|e| log::warn!("No art: {e}"))
}

/// The window has everything it needs to be seen.
#[tauri::command]
fn ready(window: WebviewWindow) {
    let _ = window.show().and_then(|_| window.set_focus());
}

#[tauri::command]
async fn run(app: AppHandle, folder: Option<PathBuf>, progress: Channel<(f32, String)>) -> Result<(), Failure> {
    let handle = app.clone();
    let done = tauri::async_runtime::spawn_blocking(move || {
        let installer = handle.state::<Installer>();
        let config = &installer.package.as_ref().map_err(|e| (e.clone(), String::new()))?.config;
        let mut last = (-1.0, String::new());
        install(config, folder.as_deref(), &app_data(&handle), &mut |part, text| {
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
        installed.location.play(&installed.instance).map_err(|e| {
            log::error!("{e:?}");
            e.to_string()
        })?;
    }
    app.exit(0);
    Ok(())
}

#[tauri::command]
fn show_log(app: AppHandle) {
    if let Some(folder) = log_file(&app).parent() {
        show(folder);
    }
}

/// What `make-installer.py` put into this program: at its end, or on the Mac into a file beside it, which the signature covers.
fn read_package() -> Result<Package, String> {
    // `tauri dev` has nothing appended: PACK=<finished installer> pnpm tauri dev
    #[cfg(debug_assertions)]
    if let Some(path) = std::env::var_os("PACK") {
        return Package::read(path.as_ref()).map_err(|e| format!("{e:#}"));
    }
    // The Linux program runs from memory, see linux-start; only this path leads to it.
    let path = if cfg!(target_os = "linux") {
        PathBuf::from("/proc/self/exe")
    } else {
        std::env::current_exe().map_err(|e| e.to_string())?
    };
    let path = if cfg!(target_os = "macos") { path.join("../../Resources/pack") } else { path };
    Package::read(&path).map_err(|e| e.to_string())
}

/// Art wants a wide window, but never one that is larger than the screen.
fn widen(window: &WebviewWindow) -> tauri::Result<()> {
    let (mut width, mut height) = (960.0, 560.0);
    let monitor = window.current_monitor()?.or(window.primary_monitor()?);
    let screen = monitor.map(|m| (m.position().to_logical::<f64>(m.scale_factor()), m.size().to_logical::<f64>(m.scale_factor())));
    if let Some((_, screen)) = screen {
        width = f64::min(width, screen.width * 0.94);
        height = f64::min(height, screen.height * 0.86);
    }
    window.set_size(LogicalSize::new(width, height))?;
    if let Some((at, screen)) = screen {
        // `center` would still reckon with the old size on some systems.
        window.set_position(LogicalPosition::new(at.x + (screen.width - width) / 2.0, at.y + (screen.height - height) * 0.45))?;
    }
    Ok(())
}

fn main() {
    // WebKitGTK shows an empty window with Nvidia's own driver otherwise.
    #[cfg(target_os = "linux")]
    if std::path::Path::new("/proc/driver/nvidia/version").exists() {
        unsafe { std::env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1") };
    }
    // Made by linux-start where a program may not run from memory
    #[cfg(target_os = "linux")]
    if let Some(copy) = std::env::current_exe().ok().filter(|exe| exe.file_name().is_some_and(|name| name.to_string_lossy().starts_with("modpack-installer~"))) {
        let _ = std::fs::remove_file(copy);
    }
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
            let package = read_package();
            let config = package.as_ref().map(|package| &package.config);
            log::info!("{} {}: {config:?}", env!("CARGO_PKG_NAME"), env!("CARGO_PKG_VERSION"));
            let window = app.get_webview_window("main").ok_or("no window")?;
            if let Ok(config) = config {
                window.set_title(&format!("{} Installer", config.name))?;
                window.set_theme(Some(if config.theme == "light" { tauri::Theme::Light } else { tauri::Theme::Dark }))?;
                if let Some(look) = &config.look {
                    widen(&window)?;
                    // What is seen until the first frame is drawn
                    window.set_background_color(Some(look.ground.parse().unwrap_or(Color(16, 17, 20, 255))))?;
                }
            }
            let seen = window.clone();
            window.on_window_event(move |event| {
                if let WindowEvent::Resized(_) = event {
                    let _ = seen.emit("minimised", seen.is_minimized().unwrap_or(false));
                }
            });
            app.manage(Installer { package, installed: Mutex::default() });
            // `ready` shows the window; should that never come, an unfinished one is better than none.
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_secs(8));
                let _ = window.show();
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![start, has_prism, art, ready, run, play_pack, show_log])
        .run(tauri::generate_context!())
        .expect("the window could not be opened");
}
