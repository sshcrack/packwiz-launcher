use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};

use super::*;

pub fn zip(path: &Path, files: &[(&str, &str)]) {
    let mut zip = zip::ZipWriter::new(File::create(path).unwrap());
    for (name, content) in files {
        zip.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
        zip.write_all(content.as_bytes()).unwrap();
    }
    zip.finish().unwrap();
}

/// A web server with files that tests may change. `Slow` sends in pieces, `Cut` stops halfway.
#[derive(Clone)]
enum Page {
    Full(Vec<u8>),
    Slow(Vec<u8>, Duration),
    Cut(Vec<u8>),
}

struct Server {
    url: String,
    pages: Arc<Mutex<HashMap<String, Page>>>,
}

impl Server {
    fn new() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let pages = Arc::new(Mutex::new(HashMap::<String, Page>::new()));
        let shared = pages.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let (mut stream, pages) = (stream.unwrap(), shared.clone());
                std::thread::spawn(move || {
                    let mut lines = BufReader::new(stream.try_clone().unwrap()).lines().map_while(Result::ok);
                    let path = lines.next().unwrap_or_default().split(' ').nth(1).unwrap_or_default().to_owned();
                    lines.take_while(|line| !line.is_empty()).for_each(drop);
                    let page = pages.lock().unwrap().get(&path).cloned();
                    let head = |n: usize| format!("HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Length: {n}\r\n\r\n");
                    let _ = match page {
                        None => stream.write_all(b"HTTP/1.1 404 Not Found\r\nConnection: close\r\nContent-Length: 0\r\n\r\n"),
                        Some(Page::Full(b)) => stream.write_all(&[head(b.len()).as_bytes(), &b].concat()),
                        Some(Page::Cut(b)) => stream.write_all(&[head(b.len()).as_bytes(), &b[..b.len() / 2]].concat()),
                        Some(Page::Slow(b, pause)) => stream.write_all(head(b.len()).as_bytes()).and_then(|_| {
                            b.chunks(b.len().div_ceil(5)).try_for_each(|part| {
                                std::thread::sleep(pause);
                                stream.write_all(part)
                            })
                        }),
                    };
                });
            }
        });
        Self { url, pages }
    }

    fn put(&self, path: &str, page: Page) {
        self.pages.lock().unwrap().insert(path.into(), page);
    }
}

struct Lab {
    dir: tempfile::TempDir,
    server: Server,
    config: PackConfig,
}

impl Lab {
    fn new() -> Self {
        let server = Server::new();
        let url = &server.url;
        server.put("/pack.toml", Page::Full(b"[versions]\nminecraft='1.20.1'\nfabric='0.16.10'".into()));
        let mut logo = Cursor::new(Vec::new());
        DynamicImage::new_rgb8(900, 300).write_to(&mut logo, ImageFormat::Png).unwrap();
        server.put("/logo.png", Page::Full(logo.into_inner()));
        let config = PackConfig {
            name: "Müller, Pack!".into(),
            packwiz_url: format!("{url}/pack.toml"),
            logo_url: format!("{url}/logo.png"),
            memory_mb: Some(5000),
            instance_id: Some("lab".into()),
            ..Default::default()
        };
        Self { dir: tempfile::tempdir().unwrap(), server, config }
    }

    fn run(&self) -> Result<String> {
        let net = Net::with_timeout(Duration::from_secs(5))?;
        let location = Location::new(self.dir.path().join("prismlauncher"), self.dir.path().to_owned());
        install_pack(&net, &self.config, &pack_versions(&net, &self.config)?, &location, &mut |p, _| assert!((0.0..=1.0).contains(&p)))
    }

    fn path(&self, path: &str) -> PathBuf {
        self.dir.path().join("instances").join(path)
    }

    fn write(&self, path: &str, text: &str) {
        fs::create_dir_all(self.path(path).parent().unwrap()).unwrap();
        fs::write(self.path(path), text).unwrap();
    }

    fn read(&self, path: &str) -> String {
        fs::read_to_string(self.path(path)).unwrap()
    }

    fn cfg(&self, instance: &str) -> Ini {
        Ini::load(&self.path(instance).join("instance.cfg")).unwrap()
    }

    fn folders(&self) -> Vec<String> {
        let mut names: Vec<_> = fs::read_dir(self.path("")).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        names.sort();
        names
    }

    fn base(&mut self, files: &[(&str, &str)]) {
        let path = self.dir.path().join("base.zip");
        zip(&path, files);
        self.server.put("/base.zip", Page::Full(fs::read(path).unwrap()));
        self.config.base_pack_url = Some(format!("{}/base.zip", self.server.url));
    }
}

#[test]
fn fresh_instance_without_base_pack() {
    let lab = Lab::new();
    assert_eq!(lab.run().unwrap(), "lab");
    let cfg = lab.cfg("lab");
    assert_eq!(cfg.get("name").unwrap(), "Müller, Pack!");
    assert_eq!(cfg.get("MaxMemAlloc").unwrap(), "5000");
    assert_eq!(cfg.get("PreLaunchCommand").unwrap(), format!("\"$INST_JAVA\" -jar packwiz_bootstrap.jar {}/pack.toml", lab.server.url));
    assert!(lab.read("lab/mmc-pack.json").contains("net.fabricmc.fabric-loader"));
    assert!(lab.path("lab/minecraft/packwiz_bootstrap.jar").is_file());
    let icon = image::open(lab.path("../icons/lab.png")).unwrap();
    assert_eq!((icon.width(), icon.height()), (256, 256));
    let shortcut = fs::read(lab.path("lab").join(SHORTCUT_ICON)).unwrap();
    let start: &[u8] = if cfg!(windows) { b"\0\0\x01\0" } else if cfg!(target_os = "macos") { b"icns" } else { b"\x89PNG" };
    assert!(shortcut.starts_with(start));
    assert_eq!(lab.folders(), ["lab"]);
}

#[test]
fn second_run_repairs_and_leaves_the_players_things() {
    let mut lab = Lab::new();
    lab.base(&[
        ("Export/instance.cfg", "[General]\nConfigVersion=1.2\nJavaPath=C:/author/java.exe\nJvmArgs=-Da\n"),
        ("Export/mmc-pack.json", r#"{"formatVersion":1,"components":[{"uid":"net.minecraft","version":"1.19"}]}"#),
        ("Export/patches/a.json", "1"),
        ("Export/.minecraft/options.txt", "from the pack"),
        ("Export/.minecraft/saves/Demo/level.dat", "from the pack"),
    ]);
    lab.run().unwrap();
    assert_eq!((lab.cfg("lab").get("JavaPath"), lab.cfg("lab").get("JvmArgs").as_deref()), (None, Some("-Da")));
    assert!(lab.read("lab/mmc-pack.json").contains("1.20.1"));

    lab.write("lab/.minecraft/options.txt", "mine");
    lab.write("lab/.minecraft/saves/Demo/level.dat", "mine");
    lab.write("lab/.minecraft/screenshots/a.png", "mine");
    fs::remove_file(lab.path("lab/.minecraft/packwiz_bootstrap.jar")).unwrap();
    fs::remove_file(lab.path("lab/patches/a.json")).unwrap();
    let mut cfg = lab.cfg("lab");
    cfg.set("name", "My name");
    cfg.set("PreLaunchCommand", "");
    cfg.set("notes", "hello");
    cfg.save(&lab.path("lab/instance.cfg")).unwrap();
    lab.config.memory_mb = Some(7000);
    assert_eq!(lab.run().unwrap(), "lab");

    let cfg = lab.cfg("lab");
    assert_eq!((cfg.get("name").unwrap().as_str(), cfg.get("notes").unwrap().as_str(), cfg.get("MaxMemAlloc").unwrap().as_str()), ("My name", "hello", "7000"));
    assert!(cfg.get("PreLaunchCommand").unwrap().contains("pack.toml"));
    for file in ["options.txt", "saves/Demo/level.dat", "screenshots/a.png"] {
        assert_eq!(lab.read(&format!("lab/.minecraft/{file}")), "mine");
    }
    assert!(lab.path("lab/.minecraft/packwiz_bootstrap.jar").is_file() && lab.path("lab/patches/a.json").is_file());
    assert_eq!(lab.folders(), ["lab"]);
}

#[test]
fn memory_set_by_the_player_stays() {
    let mut lab = Lab::new();
    lab.run().unwrap();
    let mut cfg = lab.cfg("lab");
    cfg.set("MaxMemAlloc", "9000");
    cfg.save(&lab.path("lab/instance.cfg")).unwrap();
    lab.config.memory_mb = Some(7000);
    lab.run().unwrap();
    assert_eq!(lab.cfg("lab").get("MaxMemAlloc").unwrap(), "9000");
}

#[test]
fn repairs_lost_settings() {
    let lab = Lab::new();
    lab.run().unwrap();
    lab.write("lab/minecraft/options.txt", "mine");
    fs::remove_file(lab.path("lab/instance.cfg")).unwrap();
    fs::write(lab.path("lab/mmc-pack.json"), "{ broken").unwrap();
    assert_eq!(lab.run().unwrap(), "lab");
    assert_eq!(lab.cfg("lab").get("name").unwrap(), "Müller, Pack!");
    assert!(lab.read("lab/mmc-pack.json").contains("fabric") && lab.read("lab/minecraft/options.txt") == "mine");
}

#[test]
fn takes_over_old_and_renamed_instances_but_no_others() {
    let mut lab = Lab::new();
    // The first version of the installer: random name, no mark, unquoted command
    let old = format!("[General]\nPreLaunchCommand=$INST_JAVA -jar packwiz_bootstrap.jar {}\nname=Old", lab.config.packwiz_url);
    lab.write("6f1c/instance.cfg", &old);
    assert_eq!(lab.run().unwrap(), "6f1c");
    fs::rename(lab.path("6f1c"), lab.path("renamed")).unwrap();
    lab.server.put("/moved/pack.toml", Page::Full(b"[versions]\nminecraft='1.20.1'".into()));
    lab.config.packwiz_url = format!("{}/moved/pack.toml", lab.server.url);
    assert_eq!(lab.run().unwrap(), "renamed");

    // Somebody else's instance has our name
    lab.config.instance_id = Some("other".into());
    lab.write("other/instance.cfg", "[General]\nConfigVersion=1.3\nname=mine");
    assert_eq!(lab.run().unwrap(), "other-2");
    assert_eq!(lab.run().unwrap(), "other-2");
    assert_eq!(lab.cfg("other").get("name").unwrap(), "mine");
    assert_eq!(lab.folders(), ["other", "other-2", "renamed"]);
}

#[test]
fn retry_after_a_lost_connection() {
    let mut lab = Lab::new();
    lab.base(&[("instance.cfg", ""), ("minecraft/config/a.txt", &"text ".repeat(9999))]);
    let Page::Full(good) = lab.server.pages.lock().unwrap()["/base.zip"].clone() else { unreachable!() };
    lab.server.put("/base.zip", Page::Cut(good.clone()));
    let error = format!("{:#}", lab.run().unwrap_err());
    assert!(error.contains("internet connection"), "{error}");
    assert!(!lab.path("lab").exists());
    lab.server.put("/base.zip", Page::Full(good[..good.len() / 2].into()));
    assert!(lab.run().is_err());
    lab.server.put("/base.zip", Page::Full(good));
    assert_eq!(lab.run().unwrap(), "lab");
    assert_eq!(lab.folders(), ["lab"]);
}

#[test]
fn missing_logo_is_no_error() {
    let mut lab = Lab::new();
    lab.config.logo_url = String::new();
    lab.run().unwrap();
    assert!(lab.path("../icons/lab.png").is_file());
}

#[test]
fn zip_cannot_leave_its_folder() {
    let dir = tempfile::tempdir().unwrap();
    for name in ["../evil.txt", "a/../../evil.txt", "C:/evil.txt"] {
        let path = dir.path().join("a.zip");
        zip(&path, &[(name, "x")]);
        assert!(net::unzip(&path, &dir.path().join("in/side"), &mut |_| ()).is_err(), "{name}");
    }
    assert!(!dir.path().join("evil.txt").exists() && !dir.path().join("in/evil.txt").exists());
}

#[test]
fn downloads_are_checked_and_may_be_slow() {
    let dir = tempfile::tempdir().unwrap();
    let (server, file) = (Server::new(), dir.path().join("f"));
    let net = Net::with_timeout(Duration::from_millis(600)).unwrap();
    let url = format!("{}/f", server.url);
    let hello = "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824";
    // In all longer than the timeout, but never quiet for that long
    server.put("/f", Page::Slow(b"hello".into(), Duration::from_millis(250)));
    net.file(&url, &file, Some(hello), &mut |_| ()).unwrap();
    assert!(net.file(&url, &file, Some(&hello.replace('2', "3")), &mut |_| ()).is_err());
    server.put("/f", Page::Slow(b"hello".into(), Duration::from_millis(1500)));
    assert!(net.file(&url, &file, None, &mut |_| ()).is_err());
    assert!(net.file(&format!("{url}/none"), &file, None, &mut |_| ()).is_err());
}
