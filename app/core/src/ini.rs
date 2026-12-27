//! Prism's cfg files. Prism reads and writes them with Qt's QSettings, so values follow its rules:
//! a comma outside quotes makes a list, quotes and backslashes are escaped, other letters may be `\x` codes.
//! Files without a ConfigVersion are from older launchers and follow simpler rules; Prism converts them once.

use std::fs;
use std::path::Path;

use anyhow::Result;

pub struct Ini {
    lines: Vec<String>,
}

impl Ini {
    /// Missing file = empty settings.
    pub fn load(path: &Path) -> Result<Self> {
        match fs::read(path) {
            Ok(bytes) => Ok(Self::parse(&String::from_utf8_lossy(&bytes))),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::parse("")),
            Err(e) => Err(e.into()),
        }
    }

    pub fn parse(text: &str) -> Self {
        let mut ini = Self { lines: text.trim_start_matches('\u{feff}').lines().map(str::to_owned).collect() };
        if ini.general().is_none() {
            // Keys before the first section belong to [General].
            ini.lines.insert(0, "[General]".into());
        }
        if ini.get("ConfigVersion").is_none() {
            let (start, end) = ini.general().unwrap();
            for line in &mut ini.lines[start..end] {
                *line = match line.split_once('=') {
                    Some((key, value)) if !line.starts_with(['#', ';']) => format!("{}={}", key.trim(), encode(&decode_old(value.trim()))),
                    _ => String::new(),
                };
            }
            ini.lines.retain(|line| !line.is_empty());
            // 1.2 = QSettings rules, but Prism still converts the stored lists itself.
            ini.set("ConfigVersion", "1.2");
        }
        ini
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        crate::net::write(path, (self.lines.join("\n") + "\n").as_bytes())
    }

    pub fn get(&self, key: &str) -> Option<String> {
        self.find(key).map(|i| decode(self.lines[i].split_once('=').unwrap().1.trim()))
    }

    pub fn set(&mut self, key: &str, value: &str) {
        let line = format!("{key}={}", encode(value));
        match self.find(key) {
            Some(i) => self.lines[i] = line,
            None => self.lines.insert(self.general().unwrap().0, line),
        }
    }

    pub fn remove(&mut self, key: &str) {
        while let Some(i) = self.find(key) {
            self.lines.remove(i);
        }
    }

    /// First and last+1 line inside [General]
    fn general(&self) -> Option<(usize, usize)> {
        let start = self.lines.iter().position(|line| line.trim() == "[General]")? + 1;
        let end = self.lines[start..].iter().position(|line| line.trim_start().starts_with('['));
        Some((start, end.map_or(self.lines.len(), |end| start + end)))
    }

    fn find(&self, key: &str) -> Option<usize> {
        let (start, end) = self.general()?;
        (start..end).find(|&i| self.lines[i].split_once('=').is_some_and(|(k, _)| k.trim() == key))
    }
}

fn encode(value: &str) -> String {
    if !value.is_empty() && value.chars().all(|c| c.is_ascii_alphanumeric() || "_./:+-".contains(c)) {
        return value.into();
    }
    let mut out = String::from("\"");
    if value.starts_with('@') {
        out.push('@');
    }
    let mut after_code = false;
    for c in value.chars() {
        let code = !(' '..='~').contains(&c) || (after_code && c.is_ascii_hexdigit());
        match c {
            _ if code => c.encode_utf16(&mut [0; 2]).iter().for_each(|unit| out += &format!("\\x{unit:x}")),
            '"' | '\\' => out.extend(['\\', c]),
            _ => out.push(c),
        }
        after_code = code;
    }
    out + "\""
}

fn decode(value: &str) -> String {
    let mut out: Vec<u16> = Vec::new();
    let mut chars = value.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' => {}
            '\\' => match chars.next() {
                Some('x') => {
                    let mut code = 0u32;
                    while let Some(digit) = chars.peek().and_then(|c| c.to_digit(16)) {
                        code = (code << 4 | digit) & 0xffff;
                        chars.next();
                    }
                    out.push(code as u16);
                }
                Some('n') => out.push(b'\n' as u16),
                Some('r') => out.push(b'\r' as u16),
                Some('t') => out.push(b'\t' as u16),
                Some(c) => out.extend(c.encode_utf16(&mut [0; 2]).iter()),
                None => {}
            },
            c => out.extend(c.encode_utf16(&mut [0; 2]).iter()),
        }
    }
    let text = String::from_utf16_lossy(&out);
    match text.strip_prefix("@@") {
        Some(rest) => format!("@{rest}"),
        None => text,
    }
}

fn decode_old(value: &str) -> String {
    let mut out = String::new();
    let mut chars = value.chars();
    while let Some(c) = chars.next() {
        match (c, c == '\\') {
            (_, true) => match chars.next() {
                Some('n') => out.push('\n'),
                Some('t') => out.push('\t'),
                Some(c) => out.push(c),
                None => {}
            },
            _ => out.push(c),
        }
    }
    let quoted = out.len() > 1 && out.starts_with('"') && out.ends_with('"') && out.contains([';', '=', ',']);
    if quoted { out[1..out.len() - 1].into() } else { out }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_survive() {
        for value in ["", "a", "true", r#""$INST_JAVA" -jar x.jar https://x/p?a=b,c;d"#, r"C:\Users\Jörg Ä\x", "äa1", "🦀 Pack, 2", "@x", " a ", "a\nb"] {
            assert_eq!(decode(&encode(value)), value);
        }
        // Qt reads a code as long as hex digits follow
        assert_eq!(encode("öa!"), r#""\xf6\x61!""#);
        assert_eq!(encode(r#""$J" -j"#), r#""\"$J\" -j""#);
    }

    #[test]
    fn keeps_everything_else() {
        let text = "[General]\nConfigVersion=1.3\nname=Old\nJvmArgs=\"-Da=\\\"1\\\"\"\nnotes=a\n\n[UI]\nname=other\n";
        let mut ini = Ini::parse(text);
        ini.set("name", "New, one");
        ini.set("iconKey", "k");
        assert_eq!(ini.get("JvmArgs").unwrap(), "-Da=\"1\"");
        assert_eq!(
            ini.lines.join("\n"),
            "[General]\niconKey=k\nConfigVersion=1.3\nname=\"New, one\"\nJvmArgs=\"-Da=\\\"1\\\"\"\nnotes=a\n\n[UI]\nname=other"
        );
        ini.remove("name");
        assert_eq!(ini.get("name"), None);
    }

    #[test]
    fn converts_files_of_old_launchers() {
        let ini = Ini::parse("InstanceType=OneSix\nPreLaunchCommand=\"$INST_JAVA\" -jar a.jar\nname=Mine, yours\npath=C:\\\\x\nq=\"a=b\"\n");
        assert_eq!(ini.get("InstanceType").unwrap(), "OneSix");
        assert_eq!(ini.get("PreLaunchCommand").unwrap(), "\"$INST_JAVA\" -jar a.jar");
        assert_eq!(ini.get("name").unwrap(), "Mine, yours");
        assert_eq!(ini.get("path").unwrap(), "C:\\x");
        assert_eq!(ini.get("q").unwrap(), "a=b");
        assert_eq!(ini.get("ConfigVersion").unwrap(), "1.2");
    }

    #[test]
    fn empty_file_becomes_a_section() {
        let mut ini = Ini::parse("");
        ini.set("a", "1");
        assert_eq!(ini.lines, ["[General]", "a=1", "ConfigVersion=1.2"]);
    }
}
