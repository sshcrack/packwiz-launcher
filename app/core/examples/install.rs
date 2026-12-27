//! The installation without the window, for tests: install <config.json or installer> <settings folder> [<Prism folder>]

use std::path::{Path, PathBuf};

use installer_core::{PackConfig, Package, install};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    let json = args[0].extension().is_some_and(|end| end == "json");
    let config = if json { PackConfig::parse(&std::fs::read(&args[0])?)? } else { Package::read(&args[0])?.config };
    let mut last = String::new();
    let installed = install(&config, args.get(2).map(Path::new), &args[1], &mut |part, text| {
        if text != last {
            last = text.into();
            println!("{:3.0} % {text}", part * 100.0);
        }
    })?;
    println!("{:?} in {}", installed.location.command(&installed.instance), installed.location.instances()?.display());
    Ok(())
}
