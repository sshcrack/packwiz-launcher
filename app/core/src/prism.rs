//! Finds Prism Launcher and its folders, or fetches it. `system` knows where each system keeps it.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::SystemTime;

use anyhow::{Context, Result, bail, ensure};
use serde::Deserialize;

use crate::ini::Ini;
use crate::net::{self, Net};
use crate::system;

const RELEASES: &str = "https://github.com/PrismLauncher/PrismLauncher/releases/download";
const LATEST: &str = "https://api.github.com/repos/PrismLauncher/PrismLauncher/releases/latest";

/// A file of Prism's releases: how its name starts and ends, and the one to take when GitHub does not answer
/// which release is the latest (it limits how often one may ask).
pub struct Asset {
    pub start: &'static str,
    pub end: &'static str,
    pub known: &'static str,
    pub sha256: &'static str,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Location {
    pub exe: PathBuf,
    /// What comes before Prism's own arguments, for a Flatpak
    pub args: Vec<String>,
    /// Where prismlauncher.cfg lies
    pub data: PathBuf,
}

impl Location {
    pub fn new(exe: PathBuf, data: PathBuf) -> Self {
        Self { exe, args: Vec::new(), data }
    }

    /// The command that starts an instance
    pub fn command(&self, instance: &str) -> Vec<String> {
        let mut command = vec![self.exe.to_string_lossy().into_owned()];
        command.extend(self.args.iter().cloned());
        command.extend(["-l".into(), instance.into()]);
        command
    }

    pub fn play(&self, instance: &str) -> Result<()> {
        let command = self.command(instance);
        Command::new(&self.exe)
            .args(&command[1..])
            .current_dir(self.exe.parent().unwrap_or(Path::new("/")))
            .spawn()
            .with_context(|| format!("Prism Launcher could not be started. The modpack is also {}.", system::PLACES))?;
        Ok(())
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

    fn last_used(&self) -> Option<SystemTime> {
        fs::metadata(self.data.join("prismlauncher.cfg")).and_then(|file| file.modified()).ok()
    }
}

/// Where the Prism whose program lies in `root` keeps its data. Follows the order in which Prism decides (Application.cpp).
pub fn data_folder(root: &Path, default: PathBuf) -> PathBuf {
    let variable = std::env::var_os("PRISMLAUNCHER_DATA_DIR").filter(|dir| !dir.is_empty()).map(PathBuf::from);
    data_folder_of(root, default, variable)
}

fn data_folder_of(root: &Path, default: PathBuf, variable: Option<PathBuf>) -> PathBuf {
    let user_data = root.join("UserData");
    match variable {
        Some(dir) => dir,
        // The Mac has no portable Prism.
        None if cfg!(target_os = "macos") => default,
        None if user_data.is_dir() => user_data,
        None if root.join("portable.txt").exists() => root.to_owned(),
        None => default,
    }
}

/// Prism in `folder`, or without one the installed Prism. Of several the one that has the pack counts, then the last used.
pub fn locate(folder: Option<&Path>, has_pack: impl Fn(&Location) -> bool) -> Option<Location> {
    let mut found: Vec<Location> = match folder {
        // The second one is where an earlier run put it, see `portable_target`.
        Some(folder) => [folder.to_owned(), folder.join("PrismLauncher")].iter().filter_map(|folder| system::at(folder)).collect(),
        None => system::installed(),
    };
    found.sort_by_cached_key(|location| std::cmp::Reverse((has_pack(location), location.last_used())));
    found.into_iter().next()
}

/// The folder a player chose for this pack in an earlier run.
pub fn remembered_folder(app_data: &Path, id: &str) -> Option<PathBuf> {
    let folder = PathBuf::from(fs::read_to_string(app_data.join(format!("{id}.folder"))).ok()?);
    locate(Some(&folder), |_| false).map(|_| folder)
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

/// Fetches the latest Prism. This is four fifths of the progress of installing it.
pub fn download(net: &Net, asset: &Asset, to: &Path, progress: &mut dyn FnMut(f32, &str)) -> Result<()> {
    let (url, sha256) = net.bytes(LATEST).and_then(|release| pick(&release, asset)).unwrap_or_else(|e| {
        log::warn!("Cannot ask for the latest Prism Launcher, taking the known one: {e:#}");
        let version = asset.known.trim_end_matches(asset.end).rsplit('-').next().unwrap();
        (format!("{RELEASES}/{version}/{}", asset.known), asset.sha256.into())
    });
    net.file(&url, to, Some(&sha256), &mut |p| progress(p * 0.8, "Downloading Prism Launcher"))
        .context("Prism Launcher could not be downloaded. Check your internet connection and try again.")
}

fn pick(release: &[u8], wanted: &Asset) -> Result<(String, String)> {
    #[derive(Deserialize)]
    struct Release {
        assets: Vec<File>,
    }
    #[derive(Deserialize)]
    struct File {
        name: String,
        browser_download_url: String,
        digest: Option<String>,
    }
    let release: Release = serde_json::from_slice(release)?;
    for file in release.assets {
        if file.name.starts_with(wanted.start) && file.name.ends_with(wanted.end) {
            let digest = file.digest.as_deref().and_then(|d| d.strip_prefix("sha256:")).context("no checksum")?.to_owned();
            return Ok((file.browser_download_url, digest));
        }
    }
    bail!("no fitting file in the latest release")
}

/// Holds what is not finished yet. It lies inside the target, so that a whole drive may be the target.
const HALF: &str = "prism.half~";

/// Never spreads Prism's files among others: a folder in use gets a subfolder.
pub fn portable_target(folder: &Path) -> Result<PathBuf> {
    let empty = fs::read_dir(folder).map(|dir| dir.flatten().all(|e| e.file_name() == HALF)).unwrap_or(true);
    Ok(if empty { folder.to_owned() } else { folder.join("PrismLauncher") })
}

/// Lets `extract` fill a folder and moves the result into `target`.
/// `exe` comes last: it is what tells a finished Prism from a half-unpacked one.
pub fn unpack(target: &Path, exe: &str, extract: impl FnOnce(&Path) -> Result<()>) -> Result<()> {
    let run = || -> Result<()> {
        fs::create_dir_all(target)?;
        let half = target.join(HALF);
        net::remove_dir(&half)?;
        fs::create_dir(&half)?;
        extract(&half)?;
        let mut entries: Vec<_> = fs::read_dir(&half)?.collect::<Result<_, _>>()?;
        ensure!(entries.iter().any(|e| e.file_name() == exe), "{exe} is missing in the archive");
        entries.sort_by_key(|e| e.file_name() == exe);
        for entry in entries {
            let to = target.join(entry.file_name());
            if to.is_dir() && !to.is_symlink() {
                net::remove_dir(&to)?;
            }
            net::rename(&entry.path(), &to)?;
        }
        Ok(net::remove_dir(&half)?)
    };
    run().context("Prism Launcher could not be unpacked. Choose another folder or free some space, then try again.")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn touch(path: PathBuf) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, "").unwrap();
    }

    #[cfg(not(target_os = "macos"))]
    #[test]
    fn data_folder_like_prism() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let data = |variable| data_folder_of(root, "default".into(), variable);
        assert_eq!(data(None), Path::new("default"));
        touch(root.join("portable.txt"));
        assert_eq!(data(None), root);
        fs::create_dir(root.join("UserData")).unwrap();
        assert_eq!(data(None), root.join("UserData"));
        assert_eq!(data(Some("D:/x".into())), Path::new("D:/x"));
    }

    #[test]
    fn folders_from_the_settings() {
        let dir = tempfile::tempdir().unwrap();
        let location = Location::new("prism".into(), dir.path().to_owned());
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
        let asset = |start, end| Asset { start, end, known: "", sha256: "" };
        assert_eq!(pick(release, &asset("PrismLauncher-Windows-MinGW-w64-Setup-", ".exe")).unwrap(), ("c".into(), "3".into()));
        assert!(pick(release, &asset("PrismLauncher-Windows-MinGW-w64-Portable-", ".zip")).is_err());
        assert!(pick(release, &asset("PrismLauncher-Windows-MinGW-w64-Setup-", ".zip")).is_err());
        assert!(pick(b"{}", &asset("", "")).is_err());
    }

    #[test]
    fn unpacks_over_a_broken_attempt() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("target");
        touch(target.join("lib/a.dll"));
        touch(target.join(HALF).join("rest"));
        assert!(unpack(&target, "prism", |_| Ok(())).is_err());
        assert!(target.join("lib/a.dll").exists());
        let fill = |half: &Path| {
            for file in ["prism", "lib/b.dll", "portable.txt"] {
                touch(half.join(file));
            }
            Ok(())
        };
        unpack(&target, "prism", fill).unwrap();
        assert!(target.join("lib/b.dll").is_file() && !target.join("lib/a.dll").exists());
        assert!(target.join("prism").is_file() && !target.join(HALF).exists());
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
