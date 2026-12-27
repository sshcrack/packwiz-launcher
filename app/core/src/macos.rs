//! What macOS does its own way: application bundles. Untested on a real Mac.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, ensure};

use crate::net::Net;
use crate::prism::{self, Asset, Location, data_folder};

const APP: &str = "Prism Launcher.app";
pub const PLACES: &str = "in the Applications folder of your home";

const ZIP: Asset = Asset {
    start: "PrismLauncher-macOS-",
    end: ".zip",
    known: "PrismLauncher-macOS-12.0.0.zip",
    sha256: "b39642404030a6200d3b064a5975a47c3dc32bc863e13554c46149a79d6b808b",
};

fn home() -> Result<PathBuf> {
    std::env::home_dir().context("Your home folder cannot be found.")
}

pub fn installed() -> Vec<Location> {
    let own = home().ok().map(|home| home.join("Applications"));
    let search = Command::new("mdfind").arg("kMDItemCFBundleIdentifier == 'org.prismlauncher.PrismLauncher'").output();
    let elsewhere = search.map(|found| String::from_utf8_lossy(&found.stdout).lines().map(PathBuf::from).collect::<Vec<_>>()).unwrap_or_default();
    // One in the Trash or on a disk image is not installed.
    let elsewhere = elsewhere.into_iter().filter(|app| !app.starts_with("/Volumes") && !app.components().any(|part| part.as_os_str() == ".Trash"));
    let mut found: Vec<_> = [Some("/Applications".into()), own].into_iter().flatten().filter_map(|dir: PathBuf| at(&dir)).collect();
    found.extend(elsewhere.filter_map(|app| at(&app)));
    found
}

/// Prism in this folder; the folder may be the application itself.
pub fn at(folder: &Path) -> Option<Location> {
    let app = if folder.extension().is_some_and(|end| end == "app") { folder.to_owned() } else { folder.join(APP) };
    let exe = app.join("Contents/MacOS/prismlauncher");
    let data = home().ok()?.join("Library/Application Support/PrismLauncher");
    exe.is_file().then(|| Location::new(exe, data_folder(&app, data)))
}

/// Puts Prism into `folder`, or into the user's own Applications folder, which needs no administrator.
pub fn install_prism(net: &Net, temp: &Path, folder: Option<&Path>, progress: &mut dyn FnMut(f32, &str)) -> Result<()> {
    let target = folder.map_or_else(|| Ok(home()?.join("Applications")), |folder| anyhow::Ok(folder.to_owned()))?;
    let zip = temp.join("prism.zip");
    prism::download(net, &ZIP, &zip, progress)?;
    progress(0.8, "Installing Prism Launcher");
    // Keeps links, modes and with them the signature
    prism::unpack(&target, APP, |half| {
        let done = Command::new("ditto").args(["-x", "-k"]).args([&zip, half]).output()?;
        ensure!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr).trim());
        Ok(())
    })
}

pub fn is_running(_: Option<&Location>) -> bool {
    let user = std::env::var("USER").unwrap_or_default();
    Command::new("pgrep").args(["-x", "-U", &user, "prismlauncher"]).output().is_ok_and(|found| found.status.success())
}

/// A small application that starts the pack, the way Prism makes them itself
pub fn create_shortcuts(name: &str, id: &str, location: &Location, instance: &str, icon: &Path) -> Result<()> {
    let app = home()?.join("Applications").join(format!("{name}.app"));
    let contents = app.join("Contents");
    // Something else of that name stays.
    ensure!(!app.exists() || contents.join("MacOS/start").is_file(), "{} is another application.", app.display());
    fs::create_dir_all(contents.join("MacOS"))?;
    fs::create_dir_all(contents.join("Resources"))?;
    fs::copy(icon, contents.join("Resources/icon.icns"))?;
    let command: Vec<_> = location.command(instance).iter().map(|word| format!("'{}'", word.replace('\'', r"'\''"))).collect();
    let start = contents.join("MacOS/start");
    fs::write(&start, format!("#!/bin/sh\nexec {}\n", command.join(" ")))?;
    fs::set_permissions(&start, fs::Permissions::from_mode(0o755))?;
    let id: String = id.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
    let text = |text: &str| text.replace('&', "&amp;").replace('<', "&lt;");
    let info = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleExecutable</key><string>start</string>
<key>CFBundleIconFile</key><string>icon</string>
<key>CFBundleIdentifier</key><string>me.sshcrack.modpack-installer.pack.{id}</string>
<key>CFBundleName</key><string>{}</string>
<key>CFBundlePackageType</key><string>APPL</string>
</dict></plist>
"#,
        text(name)
    );
    fs::write(contents.join("Info.plist"), info)?;
    log::info!("Shortcut {}", app.display());
    Ok(())
}

/// Opens a folder for the player.
pub fn show(folder: &Path) {
    let _ = Command::new("open").arg(folder).spawn();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_application() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(at(dir.path()), None);
        let exe = dir.path().join(APP).join("Contents/MacOS/prismlauncher");
        fs::create_dir_all(exe.parent().unwrap()).unwrap();
        fs::write(&exe, "").unwrap();
        for folder in [dir.path().to_owned(), dir.path().join(APP)] {
            let found = at(&folder).unwrap();
            assert_eq!(found.exe, exe);
            assert!(found.data.ends_with("Library/Application Support/PrismLauncher"));
        }
    }
}
