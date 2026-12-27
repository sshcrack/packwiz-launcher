//! Downloads, archives and safe file replacement.

use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, Result, ensure};
use reqwest::blocking::{Client, Response};
use sha2::{Digest, Sha256};

pub struct Net(Client);

impl Net {
    pub fn new() -> Result<Self> {
        Self::with_timeout(Duration::from_secs(20))
    }

    /// The timeout counts for connecting and for each pause in a download, not for the whole of it.
    pub fn with_timeout(timeout: Duration) -> Result<Self> {
        Ok(Self(Client::builder().user_agent("packwiz-launcher").connect_timeout(timeout).timeout(timeout).build()?))
    }

    fn get(&self, url: &str) -> Result<Response> {
        log::info!("GET {url}");
        // Players post pictures of errors; the address may not be for everybody. The log has it.
        Ok(self.0.get(url).send().and_then(|answer| answer.error_for_status()).map_err(|e| e.without_url())?)
    }

    pub fn bytes(&self, url: &str) -> Result<Vec<u8>> {
        let mut out = Vec::new();
        self.copy(url, &mut out, None, &mut |_| ())?;
        Ok(out)
    }

    /// A file of at most `limit` bytes
    pub fn small(&self, url: &str, limit: u64) -> Result<Vec<u8>> {
        let mut out = Vec::new();
        self.get(url)?.take(limit + 1).read_to_end(&mut out)?;
        ensure!(out.len() as u64 <= limit, "{url} is too large.");
        Ok(out)
    }

    /// Downloads into `to`. Whatever an earlier attempt left there is replaced.
    pub fn file(&self, url: &str, to: &Path, sha256: Option<&str>, progress: &mut dyn FnMut(f32)) -> Result<()> {
        self.copy(url, &mut File::create(to)?, sha256, progress)
    }

    fn copy(&self, url: &str, to: &mut dyn Write, sha256: Option<&str>, progress: &mut dyn FnMut(f32)) -> Result<()> {
        let mut from = self.get(url)?;
        let size = from.content_length();
        let (mut hash, mut done, mut buffer) = (Sha256::new(), 0u64, vec![0; 64 * 1024]);
        loop {
            let n = from.read(&mut buffer).context("The connection was lost.")?;
            if n == 0 {
                break;
            }
            to.write_all(&buffer[..n])?;
            hash.update(&buffer[..n]);
            done += n as u64;
            progress(size.map_or(0.0, |size| done as f32 / size.max(1) as f32));
        }
        ensure!(size.is_none_or(|size| size == done), "The connection was lost.");
        if let Some(want) = sha256 {
            let got: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
            ensure!(got.eq_ignore_ascii_case(want), "The downloaded file is damaged (sha256 {got}, expected {want}).");
        }
        Ok(())
    }
}

/// Unpacks into `to`; an entry that would land outside of it is an error.
pub fn unzip(archive: &Path, to: &Path, progress: &mut dyn FnMut(f32)) -> Result<()> {
    let mut zip = zip::ZipArchive::new(File::open(archive)?).context("The downloaded archive is damaged.")?;
    let count = zip.len();
    for i in 0..count {
        let mut entry = zip.by_index(i)?;
        let name = entry.name()?.into_owned();
        let path = entry.enclosed_name().filter(|_| !name.contains(':'));
        let path = to.join(path.with_context(|| format!("The archive holds an unsafe path: {name}"))?);
        if entry.is_dir() {
            fs::create_dir_all(&path)?;
        } else {
            fs::create_dir_all(path.parent().unwrap())?;
            io::copy(&mut entry, &mut File::create(&path)?)?;
        }
        progress((i + 1) as f32 / count as f32);
    }
    Ok(())
}

/// Replaces a file as a whole, so that an interruption never leaves half of it.
pub fn write(path: &Path, content: &[u8]) -> Result<()> {
    let new = path.with_extension("new~");
    fs::write(&new, content).and_then(|_| rename(&new, path)).with_context(|| format!("Cannot write {}", path.display()))
}

/// Virus scanners hold new files for a moment; Windows then refuses to move them.
pub fn rename(from: &Path, to: &Path) -> io::Result<()> {
    for _ in 0..20 {
        match fs::rename(from, to) {
            Err(e) if e.kind() == io::ErrorKind::PermissionDenied => std::thread::sleep(Duration::from_millis(250)),
            done => return done,
        }
    }
    fs::rename(from, to)
}

/// A folder in the temporary directory that is deleted at the end.
pub struct Temp(pub PathBuf);

impl Temp {
    pub fn new() -> Result<Self> {
        let dir = std::env::temp_dir().join(format!("packwiz-launcher-{}", std::process::id()));
        remove_dir(&dir)?;
        fs::create_dir_all(&dir)?;
        Ok(Self(dir))
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        if let Err(e) = remove_dir(&self.0) {
            log::warn!("Cannot delete {}: {e}", self.0.display());
        }
    }
}

pub fn remove_dir(dir: &Path) -> io::Result<()> {
    match fs::remove_dir_all(dir) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}
