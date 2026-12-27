//! The pack description appended to the installer: `<exe><JSON><length of the JSON as u64, little endian>`.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use url::Url;

const MAX_CONFIG: u64 = 1024 * 1024;

#[derive(Serialize, Deserialize, Debug, Clone, Default)]
pub struct PackConfig {
    pub name: String,
    pub packwiz_url: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub logo_url: String,
    /// Zip with a Prism instance. Without it the instance is built from pack.toml.
    #[serde(default)]
    pub base_pack_url: Option<String>,
    /// "dark" or "light"
    #[serde(default)]
    pub theme: String,
    /// Name of a Minecraft block texture
    #[serde(default)]
    pub background: String,
    /// Maximum memory of the instance
    #[serde(default)]
    pub memory_mb: Option<u32>,
    /// Folder name of the instance. Without it the name of the pack is used.
    #[serde(default)]
    pub instance_id: Option<String>,
}

impl PackConfig {
    /// Reads what was appended to the file `exe`.
    pub fn read_from(exe: &Path) -> Result<Self> {
        let mut file = File::open(exe).context("The installer cannot read its own file.")?;
        let size = file.metadata()?.len();
        let missing = "There is no modpack in this installer. Download it again.";
        ensure!(size > 8, missing);
        file.seek(SeekFrom::End(-8))?;
        let mut length = [0; 8];
        file.read_exact(&mut length)?;
        let length = u64::from_le_bytes(length);
        ensure!(length > 0 && length <= MAX_CONFIG.min(size - 8), missing);
        file.seek(SeekFrom::End(-8 - length as i64))?;
        let mut json = vec![0; length as usize];
        file.read_exact(&mut json)?;
        Self::parse(&json)
    }

    pub fn parse(json: &[u8]) -> Result<Self> {
        let config: Self = serde_json::from_slice(json)
            .context("The modpack description in this installer is damaged. Download it again.")?;
        ensure!(!config.name.trim().is_empty(), "The modpack in this installer has no name.");
        config.pack_url()?;
        if let Some(mb) = config.memory_mb {
            ensure!((512..=1024 * 1024).contains(&mb), "memory_mb must be at least 512, not {mb}.");
        }
        Ok(config)
    }

    /// The address of pack.toml, safe to stand in Prism's command: that splits at spaces and quotes and expands `$`.
    pub fn pack_url(&self) -> Result<String> {
        let url = Url::parse(self.packwiz_url.trim()).context("The address of the modpack is not valid.")?;
        if !matches!(url.scheme(), "http" | "https") {
            bail!("The address of the modpack must start with https://.");
        }
        Ok(url.as_str().replace('\'', "%27").replace('$', "%24").replace('\\', "%5C"))
    }

    pub fn base_pack_url(&self) -> Option<&str> {
        self.base_pack_url.as_deref().map(str::trim).filter(|url| !url.is_empty())
    }

    /// Java dislikes `!` in paths.
    pub fn id(&self) -> String {
        file_name(self.instance_id.as_deref().filter(|id| !id.trim().is_empty()).unwrap_or(&self.name)).replace('!', "_")
    }
}

/// Turns any text into a name Windows accepts for a file or folder.
pub fn file_name(text: &str) -> String {
    let name: String = text
        .trim()
        .chars()
        .map(|c| if c.is_control() || r#"<>:"/\|?*"#.contains(c) { '_' } else { c })
        .take(60)
        .collect();
    let name = name.trim_matches([' ', '.']).to_owned();
    let stem = name.split('.').next().unwrap_or_default().trim_end().to_ascii_uppercase();
    let device = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (stem.len() == 4 && (stem.starts_with("COM") || stem.starts_with("LPT")) && stem.ends_with(|c: char| c.is_ascii_digit()));
    match name.as_str() {
        "" => "modpack".into(),
        _ if device => format!("_{name}"),
        _ => name,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn exe(json: &[u8], length: u64) -> (tempfile::TempDir, std::path::PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.exe");
        std::fs::write(&path, [b"MZ program", json, &length.to_le_bytes()].concat()).unwrap();
        (dir, path)
    }

    #[test]
    fn reads_what_the_website_appends() {
        let json = r#"{"name":"Füchse","author":"a","description":"d","logo_url":"https://x/l.png","packwiz_url":"https://x/pack.toml","base_pack_url":"https://x/b.zip","theme":"dark","background":"stone"}"#;
        let (_dir, path) = exe(json.as_bytes(), json.len() as u64);
        let config = PackConfig::read_from(&path).unwrap();
        assert_eq!(config.name, "Füchse");
        assert_eq!(config.base_pack_url(), Some("https://x/b.zip"));
        assert_eq!((config.memory_mb, config.instance_id.clone()), (None, None));
        assert_eq!(config.id(), "Füchse");
    }

    #[test]
    fn small_config_with_new_fields() {
        let config =
            PackConfig::parse(br#"{"name":"A","packwiz_url":"https://x/pack.toml","memory_mb":6144,"instance_id":"my-pack","base_pack_url":""}"#)
                .unwrap();
        assert_eq!((config.memory_mb, config.id().as_str(), config.base_pack_url()), (Some(6144), "my-pack", None));
    }

    #[test]
    fn refuses_bad_configs() {
        let good = br#"{"name":"A","packwiz_url":"https://x/pack.toml"}"#;
        for length in [0, 9999, u64::MAX] {
            let (_dir, path) = exe(good, length);
            assert!(PackConfig::read_from(&path).is_err());
        }
        for bad in [
            r#"{"packwiz_url":"https://x"}"#,
            r#"{"name":" ","packwiz_url":"https://x"}"#,
            r#"{"name":"A","packwiz_url":"file:///c:/x"}"#,
            r#"{"name":"A","packwiz_url":"https://x","memory_mb":4}"#,
        ] {
            assert!(PackConfig::parse(bad.as_bytes()).is_err(), "{bad}");
        }
    }

    #[test]
    fn url_cannot_break_the_command() {
        let config = PackConfig { packwiz_url: "https://x/a b/\"'$INST_JAVA/pack.toml".into(), ..Default::default() };
        let url = config.pack_url().unwrap();
        assert!(!url.contains([' ', '"', '\'', '$', '\\']), "{url}");
    }

    #[test]
    fn names() {
        for (from, to) in [
            ("My Pack", "My Pack"),
            (" ..\\..\\evil/ ", "_.._evil_"),
            ("a: b?", "a_ b_"),
            ("Ende...", "Ende"),
            ("con", "_con"),
            ("com1.txt", "_com1.txt"),
            ("Conquest", "Conquest"),
            ("...", "modpack"),
            ("Größe!", "Größe!"),
        ] {
            assert_eq!(file_name(from), to);
        }
        assert_eq!(file_name(&"ü".repeat(300)).chars().count(), 60);
    }
}
