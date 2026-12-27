//! mmc-pack.json: which Minecraft and mod loader an instance has. packwiz-installer keeps it up to date later.

use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};

const COMPONENTS: [(&str, &str); 5] = [
    ("minecraft", "net.minecraft"),
    ("forge", "net.minecraftforge"),
    ("neoforge", "net.neoforged"),
    ("fabric", "net.fabricmc.fabric-loader"),
    ("quilt", "org.quiltmc.quilt-loader"),
];

/// `[versions]` of a pack.toml
pub fn versions(pack_toml: &str) -> Result<toml::Table> {
    let pack: toml::Table = pack_toml.parse().context("The address of the modpack does not lead to a packwiz pack.")?;
    let versions = pack.get("versions").and_then(|v| v.as_table()).cloned().unwrap_or_default();
    ensure!(versions.contains_key("minecraft"), "The modpack does not say which Minecraft version it needs.");
    Ok(versions)
}

/// Brings Minecraft and the loader in `mmc` to the versions of the pack; everything else in it stays.
pub fn apply_versions(mmc: Option<Value>, versions: &toml::Table) -> Value {
    let mut mmc = mmc.filter(|m| m["components"].is_array()).unwrap_or_else(|| json!({ "components": [] }));
    mmc["formatVersion"] = json!(1);
    let components = mmc["components"].as_array_mut().unwrap();
    let version = |loader: &str| versions.get(loader).and_then(|v| v.as_str());
    let has = |components: &[Value], uid: &str, version: &str| components.iter().any(|c| c["uid"] == uid && c["version"] == version);

    let minecraft = version("minecraft").unwrap_or_default();
    if !has(components, "net.minecraft", minecraft) {
        // LWJGL and the mappings belong to one Minecraft version. Prism adds the right ones itself.
        components.retain(|c| c["dependencyOnly"] != true);
    }
    for (loader, uid) in COMPONENTS {
        match version(loader) {
            Some(version) if has(components, uid, version) => {}
            Some(version) => {
                let new = json!({ "uid": uid, "version": version, "important": loader == "minecraft" });
                match components.iter().position(|c| c["uid"] == uid) {
                    Some(i) => components[i] = new,
                    None if loader == "minecraft" => components.insert(0, new),
                    None => components.push(new),
                }
            }
            None => components.retain(|c| c["uid"] != uid),
        }
    }
    mmc
}

#[cfg(test)]
mod tests {
    use super::*;

    fn uids(mmc: &Value) -> Vec<(String, String)> {
        let text = |v: &Value| v.as_str().unwrap().to_owned();
        mmc["components"].as_array().unwrap().iter().map(|c| (text(&c["uid"]), text(&c["version"]))).collect()
    }

    #[test]
    fn built_from_pack_toml() {
        for (loader, uid) in &COMPONENTS[1..] {
            let versions = versions(&format!("name='x'\n[versions]\n{loader}='9.1'\nminecraft='1.20.1'")).unwrap();
            let mmc = apply_versions(None, &versions);
            assert_eq!(uids(&mmc), [("net.minecraft".into(), "1.20.1".into()), (uid.to_string(), "9.1".into())]);
            assert_eq!(mmc["formatVersion"], 1);
        }
    }

    #[test]
    fn updates_an_existing_one() {
        let old = json!({"formatVersion":1,"components":[
            {"uid":"org.lwjgl3","version":"3.2","dependencyOnly":true},
            {"uid":"net.minecraft","version":"1.19","important":true,"cachedVersion":"1.19"},
            {"uid":"net.minecraftforge","version":"43"},
            {"uid":"custom.agent","version":"1"}]});
        let versions = versions("[versions]\nminecraft='1.20.1'\nfabric='0.16.10'").unwrap();
        let mmc = apply_versions(Some(old), &versions);
        let want = [("net.minecraft", "1.20.1"), ("custom.agent", "1"), ("net.fabricmc.fabric-loader", "0.16.10")];
        assert_eq!(uids(&mmc), want.map(|(a, b)| (a.into(), b.into())));
        assert_eq!(apply_versions(Some(mmc.clone()), &versions), mmc);
    }

    #[test]
    fn not_a_pack() {
        assert!(versions("<html>").is_err());
        assert!(versions("name='x'").is_err());
    }
}
