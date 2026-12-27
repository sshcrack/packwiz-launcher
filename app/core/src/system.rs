//! What only Windows has: registry, known folders, shortcuts, the list of running programs.

#[cfg(windows)]
pub use windows_impl::*;

#[cfg(windows)]
mod windows_impl {
    use std::mem::size_of;
    use std::path::{Path, PathBuf};

    use anyhow::{Context, Result};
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

    pub const SUPPORTED: bool = true;

    fn folder(id: &GUID) -> Result<PathBuf> {
        unsafe {
            let text = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None)?;
            let path = PathBuf::from(text.to_string()?);
            CoTaskMemFree(Some(text.0 as _));
            Ok(path)
        }
    }

    pub fn roaming() -> Result<PathBuf> {
        folder(&FOLDERID_RoamingAppData)
    }

    /// Places where the setup of Prism Launcher says it is. They may be stale.
    pub fn prism_folders() -> Vec<PathBuf> {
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
        .collect()
    }

    /// Whether this user has the program open.
    pub fn is_running(exe_name: &str) -> bool {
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
                found = name.eq_ignore_ascii_case(exe_name) && session(entry.th32ProcessID) == own;
                next = Process32NextW(list, &mut entry);
            }
            let _ = CloseHandle(list);
            found
        }
    }

    /// Puts a shortcut on the desktop and into the Start menu.
    pub fn create_shortcuts(name: &str, exe: &Path, arguments: &str, icon: &Path) -> Result<()> {
        unsafe {
            // Already initialised on this thread is fine as well.
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            link.SetPath(&HSTRING::from(exe))?;
            link.SetArguments(&HSTRING::from(arguments))?;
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
}

#[cfg(not(windows))]
pub use other::*;

/// Nothing here works; it lets the tests run elsewhere.
#[cfg(not(windows))]
mod other {
    use std::path::{Path, PathBuf};

    use anyhow::{Result, bail};

    pub const SUPPORTED: bool = false;

    pub fn roaming() -> Result<PathBuf> {
        bail!("This installer only works on Windows.")
    }

    pub fn prism_folders() -> Vec<PathBuf> {
        Vec::new()
    }

    pub fn is_running(_: &str) -> bool {
        false
    }

    pub fn create_shortcuts(_: &str, _: &Path, _: &str, _: &Path) -> Result<()> {
        Ok(())
    }
}
