//! What Linux does its own way: XDG folders, desktop entries, distribution packages, AppImages and Flatpak.

use std::fs::{self, File};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result};
use flate2::read::GzDecoder;

use crate::net::Net;
use crate::prism::{self, Asset, Location, data_folder};

const FLATPAK: &str = "org.prismlauncher.PrismLauncher";
/// The script that starts a portable Prism
const START: &str = "PrismLauncher";
pub const PLACES: &str = "among your applications";

/// Unlike the AppImage it needs no FUSE.
#[cfg(target_arch = "x86_64")]
const PORTABLE: Asset = Asset {
    start: "PrismLauncher-Linux-Qt6-Portable-",
    end: ".tar.gz",
    known: "PrismLauncher-Linux-Qt6-Portable-12.0.0.tar.gz",
    sha256: "2a3e849fa41c1b19721c13d8b9a4058eb883ba75bcd8986982811fbb5b4390bb",
};
#[cfg(target_arch = "aarch64")]
const PORTABLE: Asset = Asset {
    start: "PrismLauncher-Linux-aarch64-Qt6-Portable-",
    end: ".tar.gz",
    known: "PrismLauncher-Linux-aarch64-Qt6-Portable-12.0.0.tar.gz",
    sha256: "df960be5d604f82c8d5a7f96f5f46d7365adfb252e2e800dcbdb767abf8bc648",
};

struct Folders {
    home: PathBuf,
    data: PathBuf,
    path: Vec<PathBuf>,
    /// Where Flatpak keeps what is installed for everybody
    flatpak: PathBuf,
}

impl Folders {
    fn new() -> Option<Self> {
        let home = std::env::home_dir()?;
        let data = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).filter(|dir| dir.is_absolute()).unwrap_or(home.join(".local/share"));
        let path = std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()).collect();
        Some(Self { home, data, path, flatpak: "/var/lib/flatpak".into() })
    }

    /// Prism's data when it is not portable. A Prism from this installer lies there as well: its data then are where
    /// every other one looks for them, and as a portable program it can update itself.
    fn prism(&self) -> PathBuf {
        self.data.join("PrismLauncher")
    }

    fn installed(&self) -> Vec<Location> {
        let mut found: Vec<Location> = self.path.iter().filter_map(|dir| self.program(dir.join("prismlauncher"))).collect();
        found.extend(self.at(&self.prism()));
        // AppImages: where their menu entries point, then where they usually lie
        let entries = files(&self.data.join("applications")).into_iter().filter(|path| path.extension().is_some_and(|end| end == "desktop"));
        let named = |path: &Path| path.file_name().is_some_and(|name| name.to_string_lossy().to_lowercase().contains("prismlauncher"));
        found.extend(entries.filter_map(|entry| program_of(&entry)).filter(|exe| named(exe)).filter_map(|exe| self.program(exe)));
        for dir in ["Applications", ".local/bin", "Downloads", "Desktop"] {
            found.extend(self.app_image(&self.home.join(dir)));
        }
        let flatpak = self.path.iter().map(|dir| dir.join("flatpak")).find(|exe| exe.is_file());
        let app = Path::new("app").join(FLATPAK).join("current");
        if let Some(exe) = flatpak.filter(|_| [&self.data.join("flatpak"), &self.flatpak].iter().any(|dir| dir.join(&app).exists())) {
            let data = self.home.join(".var/app").join(FLATPAK).join("data/PrismLauncher");
            found.push(Location { exe, args: vec!["run".into(), FLATPAK.into()], data });
        }
        found
    }

    fn at(&self, folder: &Path) -> Option<Location> {
        self.program(folder.join(START)).or_else(|| self.program(folder.join("bin/prismlauncher"))).or_else(|| self.app_image(folder))
    }

    fn app_image(&self, folder: &Path) -> Option<Location> {
        let image = |path: &PathBuf| {
            let name = path.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
            name.starts_with("prismlauncher") && name.ends_with(".appimage")
        };
        files(folder).into_iter().find(image).and_then(|exe| self.program(exe))
    }

    fn program(&self, exe: PathBuf) -> Option<Location> {
        // Not executable is as good as not there.
        let real = exe.canonicalize().ok().filter(|real| fs::metadata(real).is_ok_and(|file| file.is_file() && file.mode() & 0o111 != 0))?;
        let folder = real.parent()?;
        let root = if folder.ends_with("bin") { folder.parent()? } else { folder };
        let data = data_folder(root, self.prism());
        Some(Location::new(exe, data))
    }
}

fn files(folder: &Path) -> Vec<PathBuf> {
    let mut files: Vec<_> = fs::read_dir(folder).into_iter().flatten().flatten().map(|entry| entry.path()).collect();
    files.sort();
    files
}

/// The program a desktop entry starts
fn program_of(entry: &Path) -> Option<PathBuf> {
    let text = fs::read_to_string(entry).ok()?;
    let exec = text.lines().find_map(|line| line.strip_prefix("Exec="))?.trim();
    let program = match exec.strip_prefix('"') {
        Some(quoted) => quoted.split('"').next(),
        None => exec.split(' ').next(),
    };
    program.map(PathBuf::from).filter(|path| path.is_absolute())
}

pub fn installed() -> Vec<Location> {
    Folders::new().map(|folders| folders.installed()).unwrap_or_default()
}

pub fn at(folder: &Path) -> Option<Location> {
    Folders::new()?.at(folder)
}

/// Unpacks Prism into `folder`, or where its data belong.
pub fn install_prism(net: &Net, temp: &Path, folder: Option<&Path>, progress: &mut dyn FnMut(f32, &str)) -> Result<()> {
    let folders = Folders::new().context("Your home folder cannot be found.")?;
    let archive = temp.join("prism.tar.gz");
    prism::download(net, &PORTABLE, &archive, progress)?;
    progress(0.8, "Installing Prism Launcher");
    let target = folder.map_or(Ok(folders.prism()), prism::portable_target)?;
    prism::unpack(&target, START, |half| Ok(tar::Archive::new(GzDecoder::new(File::open(&archive)?)).unpack(half)?))?;
    if folder.is_none() {
        let icon = target.join("share/icons/hicolor/scalable/apps").join(format!("{FLATPAK}.svg"));
        desktop_entry(&folders, FLATPAK, "Prism Launcher", &[target.join(START).to_string_lossy().into_owned()], &icon)?;
    }
    Ok(())
}

/// Whether the Prism with these data is open; it works inside its data folder. Others do not matter.
pub fn is_running(location: Option<&Location>) -> bool {
    let Some(data) = location.and_then(|location| location.data.canonicalize().ok()) else { return false };
    let user = fs::metadata("/proc/self").map(|own| own.uid()).ok();
    files(Path::new("/proc")).iter().any(|process| {
        // "prismlauncher", in the Flatpak "prismrun"
        fs::read_to_string(process.join("comm")).is_ok_and(|name| name.contains("prism"))
            && fs::metadata(process).map(|process| process.uid()).ok() == user
            && fs::read_link(process.join("cwd")).is_ok_and(|dir| dir == data)
    })
}

pub fn create_shortcuts(name: &str, id: &str, location: &Location, instance: &str, icon: &Path) -> Result<()> {
    let folders = Folders::new().context("Your home folder cannot be found.")?;
    desktop_entry(&folders, &format!("packwiz-launcher-{}", id.replace(' ', "-")), name, &location.command(instance), icon)
}

fn desktop_entry(folders: &Folders, file: &str, name: &str, command: &[String], icon: &Path) -> Result<()> {
    let applications = folders.data.join("applications");
    fs::create_dir_all(&applications)?;
    let path = applications.join(format!("{file}.desktop"));
    let exec: Vec<_> = command.iter().map(|word| quoted(word)).collect();
    let text = format!(
        "[Desktop Entry]\nType=Application\nName={}\nExec={}\nIcon={}\nCategories=Game;\n",
        escaped(name),
        exec.join(" "),
        escaped(&icon.to_string_lossy())
    );
    fs::write(&path, text).with_context(|| format!("Cannot write {}", path.display()))?;
    log::info!("Desktop entry {}", path.display());
    // Some desktops only look when told to; on the others there is nothing to do.
    let _ = Command::new("update-desktop-database").arg(&applications).output();
    Ok(())
}

fn escaped(text: &str) -> String {
    text.replace('\\', r"\\").replace(['\n', '\r'], " ")
}

/// A word of the Exec line: quoted for the command, then escaped like every value.
fn quoted(word: &str) -> String {
    let mut out = String::new();
    for c in word.chars() {
        match c {
            '%' => out.push_str("%%"),
            '"' | '`' | '$' | '\\' => out.extend(['\\', c]),
            _ => out.push(c),
        }
    }
    format!("\"{}\"", escaped(&out))
}

/// Opens a folder for the player.
pub fn show(folder: &Path) {
    let _ = Command::new("xdg-open").arg(folder).spawn();
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::{PermissionsExt, symlink};

    use super::*;

    fn program(path: &Path) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, "").unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
    }

    fn folders(dir: &tempfile::TempDir) -> Folders {
        let root = dir.path().canonicalize().unwrap();
        Folders { home: root.join("home"), data: root.join("home/.local/share"), path: vec![root.join("usr/bin")], flatpak: root.join("flatpak") }
    }

    #[test]
    fn finds_each_kind() {
        let dir = tempfile::tempdir().unwrap();
        let f = folders(&dir);
        assert_eq!(f.installed(), []);

        // Flatpak, with data of its own; without the program `flatpak` it is of no use
        fs::create_dir_all(f.flatpak.join("app").join(FLATPAK).join("current")).unwrap();
        assert_eq!(f.installed(), []);
        program(&f.path[0].join("flatpak"));
        let flatpak = f.installed().pop().unwrap();
        assert_eq!(flatpak.data, f.home.join(".var/app/org.prismlauncher.PrismLauncher/data/PrismLauncher"));
        assert_eq!(flatpak.command("a b")[1..], ["run", FLATPAK, "-l", "a b"]);

        // AppImage, first by its usual place, then by a menu entry
        let image = f.home.join("Downloads/PrismLauncher-Linux-x86_64.AppImage");
        program(&image);
        assert_eq!(f.installed()[0], Location::new(image, f.prism()));
        let image = f.home.join("my apps/prismlauncher.appimage");
        program(&image);
        fs::create_dir_all(f.data.join("applications")).unwrap();
        fs::write(f.data.join("applications/x.desktop"), format!("[Desktop Entry]\nExec=\"{}\" %U\n", image.display())).unwrap();
        assert_eq!(f.installed()[0], Location::new(image, f.prism()));

        // Distribution package
        let package = f.path[0].join("prismlauncher");
        program(&package);
        assert_eq!(f.installed()[0], Location::new(package.clone(), f.prism()));
        fs::set_permissions(&package, fs::Permissions::from_mode(0o644)).unwrap();
        assert_ne!(f.installed()[0].exe, package);
    }

    #[test]
    fn portable_and_linked_programs() {
        let dir = tempfile::tempdir().unwrap();
        let f = folders(&dir);
        let folder = f.home.join("games");
        program(&folder.join("bin/prismlauncher"));
        assert_eq!(f.at(&folder).unwrap().data, f.prism());
        program(&folder.join(START));
        fs::write(folder.join("portable.txt"), "").unwrap();
        assert_eq!(f.at(&folder).unwrap(), Location::new(folder.join(START), folder.clone()));
        fs::create_dir_all(&f.path[0]).unwrap();
        symlink(folder.join("bin/prismlauncher"), f.path[0].join("prismlauncher")).unwrap();
        assert_eq!(f.installed()[0].data, folder);
    }

    #[test]
    fn desktop_entry_survives_strange_names() {
        let dir = tempfile::tempdir().unwrap();
        let f = folders(&dir);
        desktop_entry(&f, "a", "Mine\nExec=evil", &["/a b/$x".into(), "-l".into(), r#"50% "\"#.into()], Path::new("/i.png")).unwrap();
        let text = fs::read_to_string(f.data.join("applications/a.desktop")).unwrap();
        assert!(text.contains("Name=Mine Exec=evil\n"), "{text}");
        assert!(text.contains(r#"Exec="/a b/\\$x" "-l" "50%% \\"\\\\""#), "{text}");
    }
}
