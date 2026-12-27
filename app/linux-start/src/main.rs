//! The first part of the Linux installer: `<this program><modpack-installer><what make-installer.py appends>`.
//! A program whose libraries are missing dies without a word, so this one, which needs none, looks for them first.

#[cfg(target_os = "linux")]
fn main() {
    use std::ffi::CStr;
    use std::fs::{File, OpenOptions};
    use std::io::{Seek, SeekFrom, copy};
    use std::os::fd::FromRawFd;
    use std::os::unix::fs::OpenOptionsExt;
    use std::os::unix::process::CommandExt;
    use std::process::Command;

    fn fail(text: &str) -> ! {
        eprintln!("{text}");
        let ways: [(&str, &[&str]); 3] = [("zenity", &["--error", "--text"]), ("kdialog", &["--error"]), ("notify-send", &["Installer"])];
        for (program, args) in ways {
            if Command::new(program).args(args).arg(text).status().is_ok() {
                break;
            }
        }
        std::process::exit(1)
    }

    let library: &CStr = c"libwebkit2gtk-4.1.so.0";
    if unsafe { libc::dlopen(library.as_ptr(), libc::RTLD_LAZY) }.is_null() {
        fail(
            "This installer needs WebKitGTK 4.1. Install it with your package manager, then start the installer again.\n\n\
             Debian, Ubuntu, Mint: libwebkit2gtk-4.1-0\nFedora: webkit2gtk4.1\nArch: webkit2gtk-4.1\nopenSUSE: libwebkit2gtk-4_1-0",
        );
    }
    let run = |program: &str| Command::new(program).arg0("modpack-installer").args(std::env::args_os().skip(1)).exec();
    let start = || -> std::io::Result<std::io::Error> {
        let mut own = File::open("/proc/self/exe")?;
        let length = length_of_program(&own)?;
        own.seek(SeekFrom::Start(length))?;
        // From memory: nothing to unpack, nothing to clean up.
        let memory = unsafe { libc::memfd_create(c"modpack-installer".as_ptr(), 0) };
        if memory >= 0 {
            copy(&mut own, &mut unsafe { File::from_raw_fd(libc::dup(memory)) })?;
            run(&format!("/proc/self/fd/{memory}"));
        }
        // Some systems forbid that. The installer deletes this file as soon as it runs.
        let path = std::env::temp_dir().join(format!("modpack-installer~{}", std::process::id()));
        let mut file = OpenOptions::new().write(true).create_new(true).mode(0o700).open(&path)?;
        own.seek(SeekFrom::Start(length))?;
        copy(&mut own, &mut file)?;
        drop(file);
        let error = run(&path.to_string_lossy());
        let _ = std::fs::remove_file(path);
        Ok(error)
    };
    let error = start().unwrap_or_else(|e| e);
    fail(&format!("The installer could not be started: {error}"))
}

/// The table of sections is the last thing in an ELF file.
#[cfg(target_os = "linux")]
fn length_of_program(file: &std::fs::File) -> std::io::Result<u64> {
    use std::os::unix::fs::FileExt;
    let mut head = [0; 64];
    file.read_exact_at(&mut head, 0)?;
    let u16_at = |at: usize| u16::from_le_bytes([head[at], head[at + 1]]) as u64;
    Ok(u64::from_le_bytes(head[40..48].try_into().unwrap()) + u16_at(58) * u16_at(60))
}

#[cfg(not(target_os = "linux"))]
fn main() {}
