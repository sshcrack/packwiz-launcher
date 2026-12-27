//! Finds Prism Launcher and its folders, or installs it.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};

use crate::ini::Ini;
use crate::net::{self, Net};
use crate::system;

pub const EXE: &str = "prismlauncher.exe";
const LATEST: &str = "https://api.github.com/repos/PrismLauncher/PrismLauncher/releases/latest";

/// Used when GitHub does not answer which release is the latest (it limits how often one may ask).
/// These are the MinGW builds: unlike the MSVC ones they need no Visual C++ runtime, whose setup asks for an administrator.
const KNOWN: [(&str, &str); 2] = [
    (
        "https://github.com/PrismLauncher/PrismLauncher/releases/download/12.0.0/PrismLauncher-Windows-MinGW-w64-Setup-12.0.0.exe",
        "eab1e5e92485e9468875347a2f31cedb5eaf6a4a7710c1e25fe55253af70e10f",
    ),
    (
        "https://github.com/PrismLauncher/PrismLauncher/releases/download/12.0.0/PrismLauncher-Windows-MinGW-w64-Portable-12.0.0.zip",
        "5bbcca31731ec5e267e8492899f51f983b4ee2ba79e220d1ba467c651073e593",
    ),
];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Location {
    pub exe: PathBuf,
    /// Where prismlauncher.cfg lies
    pub data: PathBuf,
}

impl Location {
    /// Follows the order in which Prism itself decides (Application.cpp).
    fn at(folder: &Path, roaming: &Path, data_dir_variable: Option<PathBuf>) -> Option<Self> {
        let exe = folder.join(EXE);
        if !exe.is_file() {
            return None;
        }
        let user_data = folder.join("UserData");
        let data = if let Some(dir) = data_dir_variable {
            dir
        } else if user_data.is_dir() {
            user_data
        } else if folder.join("portable.txt").exists() {
            folder.to_owned()
        } else {
            roaming.join("PrismLauncher")
        };
        Some(Self { exe, data })
    }

    /// A folder from prismlauncher.cfg; relative ones start at the data folder.
    fn configured(&self, key: &str, default: &str) -> Result<PathBuf> {
        let value = Ini::load(&self.data.join("prismlauncher.cfg"))?.get(key).filter(|dir| !dir.is_empty());
        // Prism writes forward slashes; taking the path apart and together again gives Windows its own.
        Ok(self.data.join(value.as_deref().unwrap_or(default)).components().collect())
    }

    pub fn instances(&self) -> Result<PathBuf> {
        self.configured("InstanceDir", "instances")
    }

    pub fn icons(&self) -> Result<PathBuf> {
        self.configured("IconsDir", "icons")
    }
}

/// Prism in `folder`, or without one the installed Prism.
pub fn locate(folder: Option<&Path>) -> Option<Location> {
    let roaming = system::roaming().ok()?;
    let variable = std::env::var_os("PRISMLAUNCHER_DATA_DIR").filter(|dir| !dir.is_empty()).map(PathBuf::from);
    let folders = match folder {
        // The second one is where an earlier run put it, see `portable_target`.
        Some(folder) => vec![folder.to_owned(), folder.join("PrismLauncher")],
        None => system::prism_folders(),
    };
    folders.iter().find_map(|folder| Location::at(folder, &roaming, variable.clone()))
}

/// The folder a player chose for this pack in an earlier run.
pub fn remembered_folder(app_data: &Path, id: &str) -> Option<PathBuf> {
    let folder = PathBuf::from(fs::read_to_string(app_data.join(format!("{id}.folder"))).ok()?);
    locate(Some(&folder)).map(|_| folder)
}

pub fn remember_folder(app_data: &Path, id: &str, folder: Option<&Path>) -> Result<()> {
    let file = app_data.join(format!("{id}.folder"));
    match folder {
        Some(folder) => {
            fs::create_dir_all(app_data)?;
            net::write(&file, folder.to_string_lossy().as_bytes())
        }
        None => fs::remove_file(file).or_else(|e| if e.kind() == std::io::ErrorKind::NotFound { Ok(()) } else { Err(e.into()) }),
    }
}

/// Installs Prism for this user, or as a portable program into `folder`.
pub fn install(net: &Net, temp: &Path, folder: Option<&Path>, progress: &mut dyn FnMut(f32, &str)) -> Result<Location> {
    let kind = if folder.is_some() { "Portable" } else { "Setup" };
    let (url, sha256) = latest(net, kind).unwrap_or_else(|e| {
        log::warn!("Cannot ask for the latest Prism Launcher, taking the known one: {e:#}");
        let (url, sha256) = KNOWN[folder.is_some() as usize];
        (url.into(), sha256.into())
    });
    let file = temp.join(if folder.is_some() { "prism.zip" } else { "prism-setup.exe" });
    net.file(&url, &file, Some(&sha256), &mut |p| progress(p * 0.8, "Downloading Prism Launcher"))
        .context("Prism Launcher could not be downloaded. Check your internet connection and try again.")?;

    progress(0.8, "Installing Prism Launcher");
    match folder {
        Some(folder) => {
            unpack_portable(&file, &portable_target(folder)?, &mut |p| progress(0.8 + p * 0.2, "Installing Prism Launcher"))
                .context("Prism Launcher could not be unpacked. Choose another folder or free some space, then try again.")?;
        }
        None => {
            let failed = "The setup of Prism Launcher did not finish. Try again, or install it yourself from prismlauncher.org.";
            let status = Command::new(&file).arg("/S").status().context(failed)?;
            ensure!(status.success(), "{failed} ({status})");
        }
    }
    locate(folder).context("Prism Launcher was installed but cannot be found. Choose its folder under Options.")
}

fn latest(net: &Net, kind: &str) -> Result<(String, String)> {
    pick(&net.bytes(LATEST)?, kind)
}

fn pick(release: &[u8], kind: &str) -> Result<(String, String)> {
    #[derive(Deserialize)]
    struct Release {
        assets: Vec<Asset>,
    }
    #[derive(Deserialize)]
    struct Asset {
        name: String,
        browser_download_url: String,
        digest: Option<String>,
    }
    let release: Release = serde_json::from_slice(release)?;
    for asset in release.assets {
        if asset.name.starts_with(&format!("PrismLauncher-Windows-MinGW-w64-{kind}-")) {
            let digest = asset.digest.as_deref().and_then(|d| d.strip_prefix("sha256:")).context("no checksum")?.to_owned();
            return Ok((asset.browser_download_url, digest));
        }
    }
    bail!("no fitting file in the latest release")
}

/// Holds what is not finished yet. It lies inside the target, so that a whole drive may be the target.
const HALF: &str = "prism.half~";

/// Never spreads Prism's files among others: a folder in use gets a subfolder.
fn portable_target(folder: &Path) -> Result<PathBuf> {
    let empty = fs::read_dir(folder).map(|dir| dir.flatten().all(|e| e.file_name() == HALF)).unwrap_or(true);
    Ok(if empty { folder.to_owned() } else { folder.join("PrismLauncher") })
}

/// The exe comes last: it is what tells a finished Prism from a half-unpacked one.
fn unpack_portable(archive: &Path, target: &Path, progress: &mut dyn FnMut(f32)) -> Result<()> {
    fs::create_dir_all(target)?;
    let half = target.join(HALF);
    net::remove_dir(&half)?;
    net::unzip(archive, &half, progress)?;
    let mut entries: Vec<_> = fs::read_dir(&half)?.collect::<Result<_, _>>()?;
    ensure!(entries.iter().any(|e| e.file_name() == EXE), "{EXE} is missing in the archive");
    entries.sort_by_key(|e| e.file_name() == EXE);
    for entry in entries {
        let to = target.join(entry.file_name());
        if to.is_dir() {
            net::remove_dir(&to)?;
        }
        net::rename(&entry.path(), &to)?;
    }
    net::remove_dir(&half)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn touch(path: PathBuf) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, "").unwrap();
    }

    #[test]
    fn data_folder_like_prism() {
        let dir = tempfile::tempdir().unwrap();
        let (folder, roaming) = (dir.path().join("Prism"), dir.path().join("Roaming"));
        assert_eq!(Location::at(&folder, &roaming, None), None);
        touch(folder.join(EXE));
        let data = |variable| Location::at(&folder, &roaming, variable).unwrap().data;
        assert_eq!(data(None), roaming.join("PrismLauncher"));
        touch(folder.join("portable.txt"));
        assert_eq!(data(None), folder);
        fs::create_dir(folder.join("UserData")).unwrap();
        assert_eq!(data(None), folder.join("UserData"));
        assert_eq!(data(Some("D:/x".into())), Path::new("D:/x"));
    }

    #[test]
    fn folders_from_the_settings() {
        let dir = tempfile::tempdir().unwrap();
        let location = Location { exe: dir.path().join(EXE), data: dir.path().to_owned() };
        assert_eq!(location.instances().unwrap(), dir.path().join("instances"));
        let elsewhere = dir.path().join("Spiele, Jörg");
        let text = format!("[General]\nConfigVersion=1.3\nInstanceDir=\"{}\"\nIconsDir=pictures\n", elsewhere.display().to_string().replace('\\', "/").replace('ö', "\\xf6"));
        fs::write(dir.path().join("prismlauncher.cfg"), text).unwrap();
        assert_eq!(location.instances().unwrap(), elsewhere);
        assert_eq!(location.icons().unwrap(), dir.path().join("pictures"));
    }

    #[test]
    fn picks_the_right_file() {
        let release = br#"{"assets":[
            {"name":"PrismLauncher-Windows-MSVC-Setup-13.exe","browser_download_url":"a","digest":"sha256:1"},
            {"name":"PrismLauncher-Windows-MinGW-w64-13.zip","browser_download_url":"b","digest":"sha256:2"},
            {"name":"PrismLauncher-Windows-MinGW-w64-Setup-13.exe","browser_download_url":"c","digest":"sha256:3"},
            {"name":"PrismLauncher-Windows-MinGW-w64-Portable-13.zip","browser_download_url":"d","digest":null}]}"#;
        assert_eq!(pick(release, "Setup").unwrap(), ("c".into(), "3".into()));
        assert!(pick(release, "Portable").is_err());
        assert!(pick(b"{}", "Setup").is_err());
    }

    #[test]
    fn portable_unpacks_over_a_broken_attempt() {
        let dir = tempfile::tempdir().unwrap();
        let zip = dir.path().join("p.zip");
        crate::install::tests::zip(&zip, &[(EXE, "exe"), ("lib/a.dll", "new"), ("portable.txt", "")]);
        let target = dir.path().join("target");
        touch(target.join("lib/a.dll"));
        touch(target.join(HALF).join("rest"));
        unpack_portable(&zip, &target, &mut |_| ()).unwrap();
        assert_eq!(fs::read_to_string(target.join("lib/a.dll")).unwrap(), "new");
        assert!(target.join(EXE).is_file() && !target.join(HALF).exists());
        assert_eq!(portable_target(&target).unwrap(), target.join("PrismLauncher"));
        touch(dir.path().join("retry").join(HALF).join("a"));
        assert_eq!(portable_target(&dir.path().join("retry")).unwrap(), dir.path().join("retry"));
        assert_eq!(portable_target(&dir.path().join("none")).unwrap(), dir.path().join("none"));
    }

    #[test]
    fn remembers_a_choice() {
        let dir = tempfile::tempdir().unwrap();
        remember_folder(dir.path(), "a", Some(Path::new("x"))).unwrap();
        assert_eq!(fs::read_to_string(dir.path().join("a.folder")).unwrap(), "x");
        remember_folder(dir.path(), "a", None).unwrap();
        remember_folder(dir.path(), "a", None).unwrap();
        assert!(!dir.path().join("a.folder").exists());
    }
}
