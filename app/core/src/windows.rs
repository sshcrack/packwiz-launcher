//! What Windows does its own way: registry, known folders, shortcuts, the list of running programs.

use std::mem::size_of;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, ensure};
use windows::Win32::Foundation::CloseHandle;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree, IPersistFile};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::RemoteDesktop::ProcessIdToSessionId;
use windows::Win32::UI::Shell::{
    FOLDERID_Desktop, FOLDERID_LocalAppData, FOLDERID_Programs, FOLDERID_RoamingAppData, IShellLinkW, KF_FLAG_DEFAULT, SHGetKnownFolderPath,
    ShellLink,
};
use windows::core::{GUID, HSTRING, Interface};
use windows_registry::CURRENT_USER;

use crate::net::{self, Net};
use crate::prism::{self, Asset, Location, data_folder};

const EXE: &str = "prismlauncher.exe";
pub const PLACES: &str = "on the desktop and in the Start menu";

/// The MinGW builds: unlike the MSVC ones they need no Visual C++ runtime, whose setup asks for an administrator.
const SETUP: Asset = Asset {
    start: "PrismLauncher-Windows-MinGW-w64-Setup-",
    end: ".exe",
    known: "PrismLauncher-Windows-MinGW-w64-Setup-12.0.0.exe",
    sha256: "eab1e5e92485e9468875347a2f31cedb5eaf6a4a7710c1e25fe55253af70e10f",
};
const PORTABLE: Asset = Asset {
    start: "PrismLauncher-Windows-MinGW-w64-Portable-",
    end: ".zip",
    known: "PrismLauncher-Windows-MinGW-w64-Portable-12.0.0.zip",
    sha256: "5bbcca31731ec5e267e8492899f51f983b4ee2ba79e220d1ba467c651073e593",
};

fn folder(id: &GUID) -> Result<PathBuf> {
    unsafe {
        let text = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None)?;
        let path = PathBuf::from(text.to_string()?);
        CoTaskMemFree(Some(text.0 as _));
        Ok(path)
    }
}

/// Places where the setup of Prism Launcher says it is. They may be stale.
pub fn installed() -> Vec<Location> {
    let value = |key: &str, name: &str| CURRENT_USER.open(key).and_then(|key| key.get_string(name)).ok();
    let handler = value(r"Software\Classes\prismlauncher\shell\open\command", "")
        .and_then(|command| Some(PathBuf::from(command.split('"').nth(1)?).parent()?.to_owned()));
    [
        handler,
        value(r"Software\PrismLauncher", "InstallDir").map(PathBuf::from),
        value(r"Software\Microsoft\Windows\CurrentVersion\Uninstall\PrismLauncher", "InstallLocation").map(PathBuf::from),
        folder(&FOLDERID_LocalAppData).ok().map(|dir| dir.join(r"Programs\PrismLauncher")),
    ]
    .into_iter()
    .flatten()
    .filter_map(|folder| at(&folder))
    .collect()
}

/// Prism in this very folder
pub fn at(place: &Path) -> Option<Location> {
    let exe = place.join(EXE);
    let roaming = folder(&FOLDERID_RoamingAppData).ok()?.join("PrismLauncher");
    exe.is_file().then(|| Location::new(exe, data_folder(place, roaming)))
}

/// Installs Prism for this user, or as a portable program into `folder`.
pub fn install_prism(net: &Net, temp: &Path, folder: Option<&Path>, progress: &mut dyn FnMut(f32, &str)) -> Result<()> {
    if let Some(folder) = folder {
        let zip = temp.join("prism.zip");
        prism::download(net, &PORTABLE, &zip, progress)?;
        let mut progress = |part| progress(0.8 + part * 0.2, "Installing Prism Launcher");
        return prism::unpack(&prism::portable_target(folder)?, EXE, |half| net::unzip(&zip, half, &mut progress));
    }
    let setup = temp.join("prism-setup.exe");
    prism::download(net, &SETUP, &setup, progress)?;
    progress(0.8, "Installing Prism Launcher");
    let failed = "The setup of Prism Launcher did not finish. Try again, or install it yourself from prismlauncher.org.";
    let status = Command::new(&setup).arg("/S").status().context(failed)?;
    ensure!(status.success(), "{failed} ({status})");
    Ok(())
}

/// Whether this user has Prism open. Its setup would kill it together with a running game, so any one counts.
pub fn is_running(_: Option<&Location>) -> bool {
    let session = |pid| {
        let mut session = 0;
        unsafe { ProcessIdToSessionId(pid, &mut session).ok().map(|_| session) }
    };
    let own = session(std::process::id());
    unsafe {
        let Ok(list) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return false };
        let mut entry = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut found = false;
        let mut next = Process32FirstW(list, &mut entry);
        while next.is_ok() && !found {
            let end = entry.szExeFile.iter().position(|c| *c == 0).unwrap_or(entry.szExeFile.len());
            let name = String::from_utf16_lossy(&entry.szExeFile[..end]);
            found = name.eq_ignore_ascii_case(EXE) && session(entry.th32ProcessID) == own;
            next = Process32NextW(list, &mut entry);
        }
        let _ = CloseHandle(list);
        found
    }
}

/// Puts a shortcut on the desktop and into the Start menu.
pub fn create_shortcuts(name: &str, _id: &str, location: &Location, instance: &str, icon: &Path) -> Result<()> {
    let exe = &location.exe;
    unsafe {
        // Already initialised on this thread is fine as well.
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        link.SetPath(&HSTRING::from(exe.as_path()))?;
        link.SetArguments(&HSTRING::from(format!("-l \"{instance}\"")))?;
        link.SetIconLocation(&HSTRING::from(icon), 0)?;
        link.SetWorkingDirectory(&HSTRING::from(exe.parent().unwrap_or(exe)))?;
        for place in [&FOLDERID_Desktop, &FOLDERID_Programs] {
            let path = folder(place)?.join(format!("{name}.lnk"));
            link.cast::<IPersistFile>()?
                .Save(&HSTRING::from(path.as_path()), true)
                .with_context(|| format!("Cannot write {}", path.display()))?;
            log::info!("Shortcut {}", path.display());
        }
    }
    Ok(())
}
/// Opens a folder for the player.
pub fn show(folder: &Path) {
    let _ = Command::new("explorer").arg(folder).spawn();
}
