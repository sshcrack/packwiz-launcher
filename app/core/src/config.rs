//! The pack description appended to the installer: `<exe><files><JSON><length of the JSON as u64, little endian>`.
//! The files, often none, lie one after the other in the order of the JSON's `files`.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use url::Url;

use crate::net::Net;

const MAX_CONFIG: u64 = 1024 * 1024;
/// A picture or video of a pack
const MAX_ART: u64 = 32 * 1024 * 1024;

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
    /// The pack's own art. Without it the window is small and plain.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub look: Option<Look>,
    /// Name and size of each file in front of this JSON
    #[serde(default, skip_serializing)]
    pub files: Vec<(String, u64)>,
}

/// Every picture, video and font is an http(s) address or the name of a file in the installer.
/// The window decides what the texts mean and passes over what it cannot use.
#[derive(Serialize, Deserialize, Debug, Clone, Default)]
#[serde(default)]
pub struct Look {
    pub layout: String,
    /// `pixel`: framed panels and buttons like those of a game
    pub style: String,
    pub pictures: Vec<String>,
    /// The same silent loop in one or more formats
    pub video: Vec<String>,
    /// The name of the pack as a picture
    pub lettering: String,
    pub font: String,
    pub accent: String,
    pub button: String,
    pub text: String,
    pub ground: String,
    /// Small print
    pub note: String,
}

/// A config together with the files that came with it
pub struct Package {
    pub config: PackConfig,
    file: PathBuf,
    /// Where the first file starts
    start: u64,
}

impl Package {
    /// Reads what was appended to `file`.
    pub fn read(file: &Path) -> Result<Self> {
        let missing = "There is no modpack in this installer. Download it again.";
        let mut from = File::open(file).context("The installer cannot read its own file.")?;
        let size = from.metadata()?.len();
        ensure!(size > 8, missing);
        from.seek(SeekFrom::End(-8))?;
        let mut length = [0; 8];
        from.read_exact(&mut length)?;
        let length = u64::from_le_bytes(length);
        ensure!(length > 0 && length <= MAX_CONFIG.min(size - 8), missing);
        let json_start = size - 8 - length;
        from.seek(SeekFrom::Start(json_start))?;
        let mut json = vec![0; length as usize];
        from.read_exact(&mut json)?;
        let config = PackConfig::parse(&json)?;
        let files = config.files.iter().try_fold(0u64, |sum, (_, size)| sum.checked_add(*size));
        let start = files.and_then(|files| json_start.checked_sub(files)).context("This installer is damaged. Download it again.")?;
        Ok(Self { config, file: file.to_owned(), start })
    }

    /// A picture, video or font of the pack
    pub fn art(&self, name: &str) -> Result<Vec<u8>> {
        let mut at = self.start;
        for (file, size) in &self.config.files {
            if file == name {
                ensure!(*size <= MAX_ART, "{name} is too large.");
                let mut from = File::open(&self.file)?;
                from.seek(SeekFrom::Start(at))?;
                let mut out = vec![0; *size as usize];
                from.read_exact(&mut out)?;
                return Ok(out);
            }
            at += size;
        }
        ensure!(name.starts_with("https://") || name.starts_with("http://"), "{name} is not in the installer.");
        Net::new()?.small(name, MAX_ART)
    }
}

impl PackConfig {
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
        let config = Package::read(&path).unwrap().config;
        assert_eq!(config.name, "Füchse");
        assert_eq!(config.base_pack_url(), Some("https://x/b.zip"));
        assert_eq!((config.memory_mb, config.instance_id.clone()), (None, None));
        assert_eq!(config.id(), "Füchse");
    }

    #[test]
    fn files_in_the_installer() {
        let json = r#"{"name":"A","packwiz_url":"https://x/pack.toml","look":{"pictures":["b","https://x/c"]},"files":[["a",3],["b",2]]}"#;
        let (_dir, path) = exe(format!("AAABB{json}").as_bytes(), json.len() as u64);
        let package = Package::read(&path).unwrap();
        assert_eq!((package.art("a").unwrap(), package.art("b").unwrap()), (b"AAA".to_vec(), b"BB".to_vec()));
        assert!(package.art("c").is_err() && package.art("/etc/passwd").is_err());
        assert_eq!(package.config.look.unwrap().pictures.len(), 2);
        let json = json.replace("3]", "9999]");
        let (_dir, path) = exe(json.as_bytes(), json.len() as u64);
        assert!(Package::read(&path).is_err());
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
            assert!(Package::read(&path).is_err());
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
