use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct ModpackConfig {
    pub id: String,
    pub name: String,
    pub author: String,
    pub description: String,
    pub logo_url: String,
    pub packwiz_url: String,
    pub base_pack_url: String,
    pub theme: String,
    pub background: String,
}

#[derive(Serialize, Deserialize, Debug)]
pub struct ModpackList {
    pub modpacks: Vec<String>,
}

pub fn get_roaming_profile_dir(app: &AppHandle) -> tauri::Result<PathBuf> {
    app.path().app_data_dir()
}

/// Gets the data directory for sshmods-new (where PrismLauncher is installed)
pub fn get_prism_launcher_dir(app: &AppHandle) -> tauri::Result<PathBuf> {
    Ok(get_roaming_profile_dir(app)?.join("prismlauncher"))
}

/// Fetches the modpack list from the server
pub async fn fetch_modpack_list(server_url: &str) -> Result<ModpackList, String> {
    let url = format!("{}/modpack_list.json", server_url.trim_end_matches('/'));

    let response = reqwest::get(&url)
        .await
        .map_err(|e| format!("Failed to fetch modpack list: {}", e))?;

    let text = response
        .text()
        .await
        .map_err(|e| format!("Failed to read response: {}", e))?;

    serde_json::from_str(&text).map_err(|e| format!("Failed to parse modpack list JSON: {}", e))
}

/// Fetches a specific modpack config from the server
pub async fn fetch_modpack_config(
    server_url: &str,
    modpack_id: &str,
) -> Result<ModpackConfig, String> {
    let base_url = server_url.trim_end_matches('/');
    let url = format!("{}/modpacks/{}/config.json", base_url, modpack_id);

    let response = reqwest::get(&url)
        .await
        .map_err(|e| format!("Failed to fetch modpack config: {}", e))?;

    let text = response
        .text()
        .await
        .map_err(|e| format!("Failed to read response: {}", e))?;

    let mut config: ModpackConfig = serde_json::from_str(&text)
        .map_err(|e| format!("Failed to parse modpack config JSON: {}", e))?;

    // Validate that the config ID matches what was requested
    if config.id != modpack_id {
        return Err("Modpack ID mismatch in config".to_string());
    }

    // Resolve relative URLs to absolute URLs
    config.logo_url = resolve_url(&config.logo_url, modpack_id, base_url);
    config.packwiz_url = resolve_url(&config.packwiz_url, modpack_id, base_url);
    config.base_pack_url = resolve_url(&config.base_pack_url, modpack_id, base_url);

    Ok(config)
}

/// Resolves a relative URL to an absolute URL based on the modpack context
fn resolve_url(url: &str, modpack_id: &str, base_url: &str) -> String {
    // If URL is already absolute, return as-is
    if url.starts_with("http://") || url.starts_with("https://") {
        return url.to_string();
    }

    // Handle root-relative paths (starting with /)
    if url.starts_with('/') {
        return format!("{}{}", base_url, url);
    }

    // Handle current directory relative paths (./)
    if url.starts_with("./") {
        return format!("{}/modpacks/{}/{}", base_url, modpack_id, &url[2..]);
    }

    // Handle parent directory relative paths (../)
    if url.starts_with("../") {
        let mut parts = vec!["modpacks", modpack_id];
        let mut remaining = url;

        while remaining.starts_with("../") {
            if !parts.is_empty() {
                parts.pop(); // Go up one directory
            }
            remaining = &remaining[3..];
        }

        // Build the final path
        if !parts.is_empty() {
            return format!("{}/{}/{}", base_url, parts.join("/"), remaining);
        } else {
            return format!("{}/{}", base_url, remaining);
        }
    }

    // Default: treat as relative to modpack directory
    format!("{}/modpacks/{}/{}", base_url, modpack_id, url)
}
