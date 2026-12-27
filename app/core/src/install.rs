//! The installation from the first download to the shortcuts.

use std::collections::VecDeque;
use std::fs::{self, File};
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, Result, ensure};
use image::imageops::FilterType;
use image::{DynamicImage, ImageFormat, RgbaImage};
use serde::{Deserialize, Serialize};

use crate::config::{PackConfig, file_name};
use crate::ini::Ini;
use crate::net::{self, Net, Temp};
use crate::prism::{self, Location};
use crate::{pack, system};

const BOOTSTRAP: &str = "packwiz_bootstrap.jar";
/// Marks an instance as ours and remembers what we last set, so that later runs leave a player's own changes alone.
const MARK: &str = "packwiz-launcher.json";
const SHORTCUT_ICON: &str = if cfg!(windows) {
    "icon.ico"
} else if cfg!(target_os = "macos") {
    "icon.icns"
} else {
    "icon.png"
};
const GAME_FOLDERS: [&str; 2] = ["minecraft", ".minecraft"];

type Progress<'a> = &'a mut dyn FnMut(f32, &str);

#[derive(Serialize, Deserialize, Default)]
struct Mark {
    id: String,
    memory_mb: Option<u32>,
}

#[derive(Clone, Debug)]
pub struct Installed {
    pub location: Location,
    pub instance: String,
}

/// Installs or repairs the pack. `folder` = a Prism the player chose, or where a portable one shall go.
/// `app_data` is the installer's own folder for settings.
pub fn install(config: &PackConfig, folder: Option<&Path>, app_data: &Path, progress: Progress) -> Result<Installed> {
    let lock = lock_file(app_data)?;
    ensure!(lock.try_lock().is_ok(), "This installer is already running in another window.");

    let net = Net::new()?;
    let temp = Temp::new()?;
    progress(0.0, "Reading the modpack");
    let versions = pack_versions(&net, config)?;

    // An open Prism would write its old settings over ours, and its setup would kill it together with a running game.
    let found = locate(config, folder);
    while system::is_running(found.as_ref()) {
        progress(0.02, "Close Minecraft and Prism Launcher to continue");
        std::thread::sleep(Duration::from_millis(500));
    }
    let location = match found {
        Some(location) => location,
        None => {
            system::install_prism(&net, &temp.0, folder, &mut |p, text| progress(0.02 + p * 0.73, text))?;
            locate(config, folder).context("Prism Launcher was installed but cannot be found. Choose its folder under Options.")?
        }
    };
    log::info!("Prism Launcher: {location:?}");

    let instance = install_pack(&net, config, &versions, &location, &mut |p, text| progress(0.75 + p * 0.23, text))?;
    progress(0.98, "Creating shortcuts");
    let icon = location.instances()?.join(&instance).join(SHORTCUT_ICON);
    system::create_shortcuts(&file_name(&config.name), &config.id(), &location, &instance, &icon)
        .context("The shortcuts could not be created. The modpack itself is installed: start it in Prism Launcher.")?;
    prism::remember_folder(app_data, &config.id(), folder)?;
    progress(1.0, "Done");
    Ok(Installed { location, instance })
}

/// One installer at a time. The file lies in the user's own folder: the temporary one may be shared.
fn lock_file(app_data: &Path) -> Result<File> {
    fs::create_dir_all(app_data)?;
    Ok(File::create(app_data.join("lock"))?)
}

/// The Prism to use
pub fn locate(config: &PackConfig, folder: Option<&Path>) -> Option<Location> {
    prism::locate(folder, |location| location.instances().and_then(|instances| find_instance(&instances, config)).is_ok_and(|found| found.is_some()))
}

fn pack_versions(net: &Net, config: &PackConfig) -> Result<toml::Table> {
    let toml = net.bytes(&config.pack_url()?).context("The modpack cannot be reached. Check your internet connection and try again.")?;
    pack::versions(&String::from_utf8_lossy(&toml))
}

/// Writes the instance and returns the name of its folder.
fn install_pack(net: &Net, config: &PackConfig, versions: &toml::Table, location: &Location, progress: Progress) -> Result<String> {
    let instances = location.instances()?;
    let id = config.id();
    let existing = find_instance(&instances, config)?;
    log::info!("Instances in {}, existing: {existing:?}", instances.display());

    // New files wait here. Prism does not take it for an instance: instance.cfg lies one level deeper.
    let half = instances.join(format!(".{id}.half~"));
    net::remove_dir(&half)?;
    let mut new = half.join("new");
    fs::create_dir_all(&new).with_context(|| format!("Cannot write to {}. Choose another folder under Options.", instances.display()))?;
    if let Some(url) = config.base_pack_url() {
        let zip = half.join("base.zip");
        net.file(url, &zip, None, &mut |p| progress(p * 0.7, "Downloading the modpack"))
            .context("The modpack could not be downloaded. Check your internet connection and try again.")?;
        net::unzip(&zip, &new, &mut |p| progress(0.7 + p * 0.2, "Unpacking the modpack")).context("The modpack could not be unpacked.")?;
        new = instance_root(new)?;
    }

    progress(0.9, "Setting up the modpack");
    let base = existing.is_none() || config.base_pack_url().is_some();
    let mmc = fs::read(if base { &new } else { existing.as_ref().unwrap() }.join("mmc-pack.json")).ok();
    let mmc = pack::apply_versions(mmc.and_then(|json| serde_json::from_slice(&json).ok()), versions);

    let target = match &existing {
        Some(existing) => {
            copy_all_but_game(&new, existing)?;
            existing.clone()
        }
        None => new.clone(),
    };
    net::write(&target.join("mmc-pack.json"), &serde_json::to_vec_pretty(&mmc)?)?;
    let game = GAME_FOLDERS.map(|name| target.join(name)).into_iter().find(|dir| dir.is_dir()).unwrap_or(target.join("minecraft"));
    fs::create_dir_all(&game)?;
    net::write(&game.join(BOOTSTRAP), include_bytes!("../assets/packwiz_bootstrap.jar"))?;
    write_icons(net, config, &location.icons()?, &target)?;
    write_settings(config, &target, existing.is_none())?;

    let folder = match existing {
        Some(existing) => existing,
        None => {
            let free = (1..).map(|n| instances.join(if n == 1 { id.clone() } else { format!("{id}-{n}") })).find(|dir| !dir.exists()).unwrap();
            net::rename(&new, &free).context("The new instance could not be put in its place. Try again.")?;
            free
        }
    };
    net::remove_dir(&half)?;
    Ok(folder.file_name().unwrap().to_string_lossy().into_owned())
}

/// The instance of an earlier run, also when it was renamed or made by the first version of this installer.
fn find_instance(instances: &Path, config: &PackConfig) -> Result<Option<PathBuf>> {
    let (id, url) = (config.id(), config.pack_url()?);
    let ours = |dir: &Path| {
        let mark = fs::read(dir.join(MARK)).ok().and_then(|json| serde_json::from_slice::<Mark>(&json).ok());
        let command = Ini::load(&dir.join("instance.cfg")).ok().and_then(|cfg| cfg.get("PreLaunchCommand")).unwrap_or_default();
        match mark {
            Some(mark) if mark.id == id => true,
            // Two packs may share an address only when they say so by their own ids.
            Some(_) if config.instance_id.is_some() => false,
            _ => command.contains(BOOTSTRAP) && command.split_whitespace().any(|word| word == url || word == config.packwiz_url),
        }
    };
    let Ok(dir) = fs::read_dir(instances) else { return Ok(None) };
    let mut found: Vec<PathBuf> = dir.flatten().map(|e| e.path()).filter(|path| ours(path)).collect();
    // A copy made in Prism carries the mark as well; the original keeps the name.
    found.sort_by_key(|path| (path.file_name().is_none_or(|name| *name != *id), path.clone()));
    Ok(found.into_iter().next())
}

/// The folder in an unpacked zip that is the instance: exports have it at the top or one folder down.
fn instance_root(dir: PathBuf) -> Result<PathBuf> {
    let mut queue = VecDeque::from([(dir, 0)]);
    while let Some((dir, depth)) = queue.pop_front() {
        if dir.join("mmc-pack.json").is_file() || dir.join("instance.cfg").is_file() {
            return Ok(dir);
        }
        if depth < 2 {
            queue.extend(fs::read_dir(&dir)?.flatten().filter(|e| e.path().is_dir()).map(|e| (e.path(), depth + 1)));
        }
    }
    anyhow::bail!("The base modpack holds no Prism instance.")
}

/// The game folder belongs to the player and to packwiz, instance.cfg to the player.
fn copy_all_but_game(from: &Path, to: &Path) -> Result<()> {
    for entry in fs::read_dir(from)?.flatten() {
        let name = entry.file_name();
        if !GAME_FOLDERS.iter().any(|game| name == *game) && name != "instance.cfg" {
            copy(&entry.path(), &to.join(name))?;
        }
    }
    Ok(())
}

fn copy(from: &Path, to: &Path) -> Result<()> {
    if from.is_dir() {
        fs::create_dir_all(to)?;
        fs::read_dir(from)?.flatten().try_for_each(|entry| copy(&entry.path(), &to.join(entry.file_name())))
    } else {
        fs::copy(from, to).map(|_| ()).with_context(|| format!("Cannot write {}", to.display()))
    }
}

fn write_settings(config: &PackConfig, instance: &Path, new: bool) -> Result<()> {
    let path = instance.join("instance.cfg");
    let new = new || !path.exists();
    let mut cfg = Ini::load(&path)?;
    let old: Option<Mark> = if new { None } else { fs::read(instance.join(MARK)).ok().and_then(|json| serde_json::from_slice(&json).ok()) };
    if new {
        cfg.set("InstanceType", "OneSix");
        cfg.set("name", config.name.trim());
        cfg.set("iconKey", &config.id());
        // The Java of the author's PC. Without it Prism finds or downloads a fitting one.
        for key in ["JavaPath", "OverrideJavaLocation", "AutomaticJava", "JavaSignature", "JavaVersion", "JavaArchitecture", "JavaRealArchitecture", "JavaVendor"] {
            cfg.remove(key);
        }
    }
    cfg.set("OverrideCommands", "true");
    cfg.set("PreLaunchCommand", &format!("\"$INST_JAVA\" -jar {BOOTSTRAP} {}", config.pack_url()?));

    let mut memory = old.as_ref().and_then(|mark| mark.memory_mb);
    if let Some(mb) = config.memory_mb {
        let current = (cfg.get("OverrideMemory").as_deref() == Some("true")).then(|| cfg.get("MaxMemAlloc")?.parse().ok()).flatten();
        if old.is_none() || current == memory {
            cfg.set("OverrideMemory", "true");
            cfg.set("MaxMemAlloc", &mb.to_string());
            memory = Some(mb);
        }
    }
    cfg.save(&path)?;
    net::write(&instance.join(MARK), &serde_json::to_vec(&Mark { id: config.id(), memory_mb: memory })?)
}

/// One picture for Prism's list, one for the shortcuts. A missing logo does not stop the installation.
fn write_icons(net: &Net, config: &PackConfig, icons: &Path, instance: &Path) -> Result<()> {
    let (png, shortcut) = (icons.join(format!("{}.png", config.id())), instance.join(SHORTCUT_ICON));
    let logo = net.bytes(&config.logo_url).and_then(|bytes| Ok(image::load_from_memory(&bytes)?));
    let logo = match logo {
        Ok(logo) => logo,
        Err(e) => {
            log::warn!("No logo from {:?}: {e:#}", config.logo_url);
            if png.is_file() && shortcut.is_file() {
                return Ok(());
            }
            image::load_from_memory(include_bytes!("../assets/icon.png"))?
        }
    };
    let logo = square(&logo);
    let encode = |format| -> Result<Vec<u8>> {
        let mut out = Cursor::new(Vec::new());
        logo.write_to(&mut out, format)?;
        Ok(out.into_inner())
    };
    fs::create_dir_all(icons)?;
    let picture = encode(ImageFormat::Png)?;
    net::write(&png, &picture)?;
    let icon = match SHORTCUT_ICON {
        "icon.ico" => encode(ImageFormat::Ico)?,
        "icon.icns" => icns(&picture),
        _ => picture,
    };
    net::write(&shortcut, &icon)
}

/// Apple's icon file with a single picture, a png of 256 pixels
fn icns(png: &[u8]) -> Vec<u8> {
    let size = |n: usize| (n as u32).to_be_bytes();
    [b"icns", &size(png.len() + 16)[..], b"ic08", &size(png.len() + 8), png].concat()
}

/// 256 is the largest size an ico can have.
fn square(logo: &DynamicImage) -> DynamicImage {
    let small = logo.width().max(logo.height()) <= 64;
    let logo = logo.resize(256, 256, if small { FilterType::Nearest } else { FilterType::Lanczos3 }).to_rgba8();
    let mut out = RgbaImage::new(256, 256);
    image::imageops::overlay(&mut out, &logo, (256 - logo.width() as i64) / 2, (256 - logo.height() as i64) / 2);
    out.into()
}

#[cfg(test)]
#[path = "tests.rs"]
pub mod tests;
